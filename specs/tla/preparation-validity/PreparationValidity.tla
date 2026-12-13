------------------------- MODULE PreparationValidity -------------------------
(***************************************************************************)
(* Witnessed reuse of ordered preparation availability.                    *)
(*                                                                         *)
(* Two actors each hold melee work against the other. A branch is the live *)
(* game, one candidate clone, or one retained snapshot for rewinds. Actor  *)
(* records carry mutation stamps from one process-wide allocator; a World  *)
(* edit makes a new allocation, and a freed allocation may be reused.      *)
(*                                                                         *)
(* The game copies its table with each clone. This model instead lets      *)
(* every branch read and write one shared table, a strictly harder case:   *)
(* any entry a copied table could offer some branch is offered here too.   *)
(*                                                                         *)
(* Awareness edits republish a record without changing anything the check  *)
(* reads, and a creature's time projection is constant from its record's   *)
(* settlement until its next change. Without contextual recovery, a        *)
(* witness matches across both; see Stable and PartyMatch.                 *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS Values, MaxStamp, MaxTick, Ids, MaxSteps, None

Actors == {1, 2}
Other(a) == 3 - a
\* A change point past every tick: the creature needs no active time.
Never == MaxTick + 1
Branches == {"live", "cand", "snap"}

VARIABLES
    br,         \* branch name -> branch state, or None
    cache,      \* owner -> [w |-> witness, r |-> result], or None
    nextStamp,  \* process-wide stamp allocator
    snapNext,   \* allocator value when the snapshot was taken (mutant use only)
    lastCheck,  \* <<branch, "hit", "relaxed" or "miss", result>> of the latest check
    lastEvent,  \* latest structural event on the live branch
    steps       \* bounded exploration depth

vars == <<br, cache, nextStamp, snapNext, lastCheck, lastEvent, steps>>

Clock(b, a) == IF b.frozen[a] THEN b.frozenAt[a] ELSE b.tick

(* A creature's time projection: the settled creature from its record's  *)
(* settlement until its next change, something else outside that span.     *)
Projection(b, x) ==
    IF b.change[x] = Never \/ (b.since[x] <= Clock(b, x) /\ Clock(b, x) < b.change[x])
    THEN 0 ELSE 1

(* Contextual recovery reads sensed hostility at the projection's          *)
(* endpoint, which no record publication tracks: here, the raw clock.      *)
Recovery(b, a) ==
    IF b.recov[a] \/ b.recov[Other(a)] THEN Clock(b, a) ELSE 0

(* The canonical check reads both records (never their awareness), both   *)
(* projections and frozen bits, and the World. Any answer sensitive to      *)
(* every input serves; stamp 0 is an absent (detached) actor.              *)
Truth(b, a) ==
    /\ b.stamp[a] # 0 /\ b.stamp[Other(a)] # 0
    /\ ~b.frozen[a] /\ ~b.frozen[Other(a)]
    /\ (b.rec[a] + b.rec[Other(a)] + Projection(b, a) + Projection(b, Other(a))
        + Recovery(b, a) + b.world) % 2 = 0

(* The stamp of the last publication that may have changed more than      *)
(* awareness: the record's own stamp unless only awareness edits followed. *)
Substance(b, x) == IF b.subst[x] # 0 THEN b.subst[x] ELSE b.stamp[x]

Party(b, x) ==
    [stamp |-> b.stamp[x], subst |-> Substance(b, x), clock |-> Clock(b, x),
     frozen |-> b.frozen[x]]

Witness(b, a) ==
    [owner |-> Party(b, a), target |-> Party(b, Other(a)),
     recov |-> <<b.recov[a], b.recov[Other(a)]>>, wid |-> b.wid]

(* Clocks at which a stored entry's party projects the same creature:     *)
(* every clock without active time, the settled span when the recorded     *)
(* clock lies inside it, otherwise none (only the recorded clock).          *)
Stable(b, x) ==
    IF b.change[x] = Never THEN <<0, Never + 1>>
    ELSE IF b.since[x] <= Clock(b, x) /\ Clock(b, x) < b.change[x]
    THEN <<b.since[x], b.change[x]>>
    ELSE <<1, 0>>

PartyMatch(p, q, span, relaxed) ==
    /\ p.frozen = q.frozen
    /\ p.stamp = q.stamp \/ (relaxed /\ p.subst = q.subst)
    /\ p.clock = q.clock \/ (relaxed /\ span[1] <= q.clock /\ q.clock < span[2])

Matches(e, w) ==
    LET relaxed == ~(e.w.recov[1] \/ e.w.recov[2]) /\ ~(w.recov[1] \/ w.recov[2])
    IN /\ PartyMatch(e.w.owner, w.owner, e.spans[1], relaxed)
       /\ PartyMatch(e.w.target, w.target, e.spans[2], relaxed)
       /\ e.w.recov = w.recov
       /\ e.w.wid = w.wid

Exact(e, w) ==
    /\ e.w.owner.stamp = w.owner.stamp /\ e.w.owner.clock = w.owner.clock
    /\ e.w.target.stamp = w.target.stamp /\ e.w.target.clock = w.target.clock

(* Absent stamps are unknown evidence: canonical path, nothing recorded.  *)
Eligible(b, a) == b.stamp[a] # 0 /\ b.stamp[Other(a)] # 0

Hit(b, a) == Eligible(b, a) /\ cache[a] # None /\ Matches(cache[a], Witness(b, a))

Present == {n \in Branches : br[n] # None}
Mutable == {"live", "cand"} \cap Present

(* World allocations held strongly by a branch, and weakly by an entry.   *)
Strong == {br[n].wid : n \in Present}
Weak == {cache[a].w.wid : a \in {x \in Actors : cache[x] # None}}
Held == Strong \cup Weak
FreeIds == Ids \ Held

Init ==
    /\ br = [n \in Branches |->
                IF n = "live"
                THEN [rec |-> [a \in Actors |-> 0],
                      stamp |-> [a \in Actors |-> a],
                      subst |-> [a \in Actors |-> 0],
                      since |-> [a \in Actors |-> 0],
                      change |-> [a \in Actors |-> IF a = 1 THEN 1 ELSE Never],
                      recov |-> [a \in Actors |-> FALSE],
                      pending |-> [a \in Actors |-> TRUE],
                      frozen |-> [a \in Actors |-> FALSE],
                      frozenAt |-> [a \in Actors |-> 0],
                      tick |-> 0,
                      world |-> 0,
                      wid |-> 1]
                ELSE None]
    /\ cache = [a \in Actors |-> None]
    /\ nextStamp = 3
    /\ snapNext = 3
    /\ lastCheck = None
    /\ lastEvent = None
    /\ steps = 0

Fresh == nextStamp <= MaxStamp
SetBranch(n, b) == br' = [br EXCEPT ![n] = b]
Quiet == UNCHANGED <<cache, snapNext, lastCheck, lastEvent>>

(* Any record edit, including one that restores an earlier value, and    *)
(* replacing or resuming work: the record is republished. Its creature     *)
(* keeps an earlier settlement, whose change may already have passed.      *)
Mutate(n, a, v) ==
    /\ Fresh /\ br[n].stamp[a] # 0
    /\ SetBranch(n, [br[n] EXCEPT !.rec[a] = v, !.pending[a] = TRUE,
                                  !.stamp[a] = nextStamp, !.subst[a] = 0])
    /\ nextStamp' = nextStamp + 1
    /\ Quiet

(* Settling the creature at its clock schedules its next change.          *)
Settle(n, a, c) ==
    LET b == br[n] IN
    /\ Fresh /\ b.stamp[a] # 0
    /\ SetBranch(n, [b EXCEPT !.stamp[a] = nextStamp, !.subst[a] = 0,
                              !.since[a] = Clock(b, a), !.change[a] = c])
    /\ nextStamp' = nextStamp + 1
    /\ Quiet

(* Gaining or losing contextual recovery republishes the record.          *)
ToggleRecovery(n, a) ==
    /\ Fresh /\ br[n].stamp[a] # 0
    /\ SetBranch(n, [br[n] EXCEPT !.recov[a] = ~@, !.stamp[a] = nextStamp,
                                  !.subst[a] = 0])
    /\ nextStamp' = nextStamp + 1
    /\ Quiet

(* An awareness-only edit republishes the record and keeps its substance.  *)
Aware(n, a) ==
    LET b == br[n] IN
    /\ Fresh /\ b.stamp[a] # 0
    /\ SetBranch(n, [b EXCEPT !.stamp[a] = nextStamp,
                              !.subst[a] = Substance(b, a)])
    /\ nextStamp' = nextStamp + 1
    /\ Quiet

(* Detaching removes the record; reattaching publishes a new one.         *)
Detach(n, a) ==
    /\ br[n].stamp[a] # 0
    /\ SetBranch(n, [br[n] EXCEPT !.stamp[a] = 0])
    /\ UNCHANGED nextStamp /\ Quiet

Reattach(n, a, v) ==
    /\ Fresh /\ br[n].stamp[a] = 0
    /\ SetBranch(n, [br[n] EXCEPT !.rec[a] = v, !.stamp[a] = nextStamp,
                                  !.subst[a] = 0])
    /\ nextStamp' = nextStamp + 1
    /\ Quiet

(* Freezing stops a clock without editing the record. The game also       *)
(* settles time first; this model deliberately omits that republication.   *)
Freeze(n, a) ==
    /\ ~br[n].frozen[a]
    /\ SetBranch(n, [br[n] EXCEPT !.frozen[a] = TRUE, !.frozenAt[a] = br[n].tick])
    /\ UNCHANGED nextStamp /\ Quiet

Thaw(n, a) ==
    /\ br[n].frozen[a]
    /\ SetBranch(n, [br[n] EXCEPT !.frozen[a] = FALSE])
    /\ UNCHANGED nextStamp /\ Quiet

Tick(n) ==
    /\ br[n].tick < MaxTick
    /\ SetBranch(n, [br[n] EXCEPT !.tick = @ + 1])
    /\ UNCHANGED nextStamp /\ Quiet

(* A World edit is a new allocation: the lowest identity nothing holds.   *)
EditWorld(n, v) ==
    /\ FreeIds # {}
    /\ \E id \in FreeIds :
        /\ \A other \in FreeIds : id <= other
        /\ SetBranch(n, [br[n] EXCEPT !.world = v, !.wid = id])
    /\ UNCHANGED nextStamp /\ Quiet

(* One ordered-resolution check. Only available results are recorded: an *)
(* unavailable result interrupts the work and republishes its owner. A     *)
(* relaxed reuse renews its entry with the current witness and keeps the   *)
(* stored spans.                                                           *)
Check(n, a) ==
    LET b == br[n]
        reused == Hit(b, a)
        result == IF reused THEN cache[a].r ELSE Truth(b, a)
    IN
    /\ b.pending[a]
    /\ result \/ b.stamp[a] = 0 \/ Fresh
    /\ cache' = IF Eligible(b, a) /\ ~reused /\ result
                THEN [cache EXCEPT ![a] = [w |-> Witness(b, a), r |-> result,
                                           spans |-> <<Stable(b, a), Stable(b, Other(a))>>]]
                ELSE IF reused /\ ~Exact(cache[a], Witness(b, a))
                THEN [cache EXCEPT ![a].w = Witness(b, a)]
                ELSE cache
    /\ IF result \/ b.stamp[a] = 0
       THEN UNCHANGED <<br, nextStamp>>
       ELSE /\ SetBranch(n, [b EXCEPT !.pending[a] = FALSE, !.stamp[a] = nextStamp,
                                      !.subst[a] = 0])
            /\ nextStamp' = nextStamp + 1
    /\ lastCheck' = <<n, IF ~reused THEN "miss"
                         ELSE IF Exact(cache[a], Witness(b, a)) THEN "hit"
                         ELSE "relaxed", result>>
    /\ UNCHANGED <<snapNext, lastEvent>>

Fork ==
    /\ br["cand"] = None
    /\ SetBranch("cand", br["live"])
    /\ UNCHANGED nextStamp /\ Quiet

Commit ==
    /\ br["cand"] # None
    /\ br' = [br EXCEPT !["live"] = br["cand"], !["cand"] = None]
    /\ lastEvent' = "commit"
    /\ UNCHANGED <<cache, nextStamp, snapNext, lastCheck>>

Discard ==
    /\ br["cand"] # None
    /\ SetBranch("cand", None)
    /\ lastEvent' = "discard"
    /\ UNCHANGED <<cache, nextStamp, snapNext, lastCheck>>

Save ==
    /\ SetBranch("snap", br["live"])
    /\ snapNext' = nextStamp
    /\ UNCHANGED <<cache, nextStamp, lastCheck, lastEvent>>

(* The allocator is process-wide: a rewind never restores it.             *)
Rewind ==
    /\ br["snap"] # None
    /\ SetBranch("live", br["snap"])
    /\ lastEvent' = "rewind"
    /\ UNCHANGED <<cache, snapNext, lastCheck>>
    /\ UNCHANGED nextStamp

Next ==
  /\ steps < MaxSteps
  /\ steps' = steps + 1
  /\ \/ \E n \in Mutable, a \in Actors, v \in Values :
           Mutate(n, a, v) \/ Reattach(n, a, v)
     \/ \E n \in Mutable, a \in Actors, c \in 1..Never : Settle(n, a, c)
     \/ \E n \in Mutable, a \in Actors :
           \/ Detach(n, a) \/ Freeze(n, a) \/ Thaw(n, a) \/ Check(n, a)
           \/ Aware(n, a) \/ ToggleRecovery(n, a)
     \/ \E n \in Mutable : Tick(n)
     \/ \E n \in Mutable, v \in Values : EditWorld(n, v)
     \/ Fork \/ Commit \/ Discard \/ Save \/ Rewind

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ nextStamp \in 3..(MaxStamp + 1)
    /\ \A n \in Present : br[n].wid \in Ids /\ br[n].tick \in 0..MaxTick

(* Every entry any branch would reuse gives that branch's canonical       *)
(* answer. Each decision is then canonical, so interruptions happen at the *)
(* same boundary and in the same actor order as without the table.         *)
ReuseIsCanonical ==
    \A n \in Present, a \in Actors :
        Hit(br[n], a) => cache[a].r = Truth(br[n], a)

=============================================================================
