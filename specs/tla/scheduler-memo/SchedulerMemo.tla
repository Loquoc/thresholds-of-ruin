---------------------------- MODULE SchedulerMemo ----------------------------
(***************************************************************************)
(* Witnessed reuse of the scheduler's next actor.                          *)
(*                                                                         *)
(* A branch is the live game, one candidate clone, or one retained         *)
(* snapshot for rewinds. The scheduler reads every actor record, the       *)
(* clock, which actors are frozen and which wait at an input boundary.     *)
(* Each actor publication, including one that restores an earlier value,   *)
(* takes a fresh head from one process-wide allocator; an exhausted        *)
(* allocator leaves no head (0). Freezing, thawing, boundary changes and   *)
(* time publish no actor.                                                  *)
(*                                                                         *)
(* The game copies its single entry with each clone. This model instead    *)
(* lets every branch read and write one shared set of entries, a strictly  *)
(* harder case: any entry a copied slot could offer some branch is offered *)
(* here too.                                                               *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS Values, MaxStamp, MaxTick, MaxSteps, None

Actors == {1, 2}
Branches == {"live", "cand", "snap"}

VARIABLES
    br,         \* branch name -> branch state, or None
    entries,    \* recorded [w |-> witness, r |-> answer]
    nextStamp,  \* process-wide head allocator
    snapNext,   \* allocator value when the snapshot was taken (mutant use only)
    lastCheck,  \* <<branch, "hit" or "miss">> of the latest check
    lastEvent,  \* latest event on any branch
    steps       \* bounded exploration depth

vars == <<br, entries, nextStamp, snapNext, lastCheck, lastEvent, steps>>

(* Any answer sensitive to every input serves: the inputs themselves.     *)
Answer(b) == <<b.rec, b.tick, b.frozen, b.bound>>

Witness(b) == <<b.head, b.tick, b.frozen, b.bound>>

(* No head is unknown evidence: canonical path, nothing recorded.         *)
Eligible(b) == b.head # 0

Matches(b, e) == Eligible(b) /\ e.w = Witness(b)

Present == {n \in Branches : br[n] # None}
Mutable == {"live", "cand"} \cap Present

Init ==
    /\ br = [n \in Branches |->
                IF n = "live"
                THEN [rec |-> [a \in Actors |-> 0],
                      frozen |-> [a \in Actors |-> FALSE],
                      bound |-> [a \in Actors |-> FALSE],
                      tick |-> 0,
                      head |-> 1]
                ELSE None]
    /\ entries = {}
    /\ nextStamp = 2
    /\ snapNext = 2
    /\ lastCheck = None
    /\ lastEvent = None
    /\ steps = 0

SetBranch(n, b) == br' = [br EXCEPT ![n] = b]
Quiet(event) ==
    /\ lastEvent' = event
    /\ UNCHANGED <<entries, snapNext, lastCheck>>

(* Any record edit, insertion or removal publishes a fresh head.         *)
Publish(n, a, v) ==
    /\ SetBranch(n, [br[n] EXCEPT !.rec[a] = v,
                                  !.head = IF nextStamp <= MaxStamp THEN nextStamp ELSE 0])
    /\ nextStamp' = IF nextStamp <= MaxStamp THEN nextStamp + 1 ELSE nextStamp
    /\ Quiet("publish")

(* Freezing a settled actor at the current tick publishes nothing.       *)
Freeze(n, a, f) ==
    /\ br[n].frozen[a] # f
    /\ SetBranch(n, [br[n] EXCEPT !.frozen[a] = f])
    /\ UNCHANGED nextStamp /\ Quiet("freeze")

Boundary(n, a, f) ==
    /\ br[n].bound[a] # f
    /\ SetBranch(n, [br[n] EXCEPT !.bound[a] = f])
    /\ UNCHANGED nextStamp /\ Quiet("boundary")

Tick(n) ==
    /\ br[n].tick < MaxTick
    /\ SetBranch(n, [br[n] EXCEPT !.tick = @ + 1])
    /\ UNCHANGED nextStamp /\ Quiet("tick")

(* One scheduler query: reuse a matching entry, otherwise scan and record. *)
Check(n) ==
    LET b == br[n]
        hit == \E e \in entries : Matches(b, e)
    IN
    /\ entries' = IF hit \/ ~Eligible(b)
                  THEN entries
                  ELSE entries \cup {[w |-> Witness(b), r |-> Answer(b)]}
    /\ lastCheck' = <<n, IF hit THEN "hit" ELSE "miss">>
    /\ UNCHANGED <<br, nextStamp, snapNext, lastEvent>>

Fork ==
    /\ br["cand"] = None
    /\ SetBranch("cand", br["live"])
    /\ UNCHANGED nextStamp /\ Quiet("fork")

Commit ==
    /\ br["cand"] # None
    /\ br' = [br EXCEPT !["live"] = br["cand"], !["cand"] = None]
    /\ UNCHANGED nextStamp /\ Quiet("commit")

Discard ==
    /\ br["cand"] # None
    /\ SetBranch("cand", None)
    /\ UNCHANGED nextStamp /\ Quiet("discard")

Save ==
    /\ SetBranch("snap", br["live"])
    /\ snapNext' = nextStamp
    /\ lastEvent' = "save"
    /\ UNCHANGED <<entries, nextStamp, lastCheck>>

(* The allocator is process-wide: a rewind never restores it.             *)
Rewind ==
    /\ br["snap"] # None
    /\ SetBranch("live", br["snap"])
    /\ UNCHANGED nextStamp
    /\ Quiet("rewind")

Next ==
  /\ steps < MaxSteps
  /\ steps' = steps + 1
  /\ \/ \E n \in Mutable, a \in Actors, v \in Values : Publish(n, a, v)
     \/ \E n \in Mutable, a \in Actors, f \in BOOLEAN :
           Freeze(n, a, f) \/ Boundary(n, a, f)
     \/ \E n \in Mutable : Tick(n) \/ Check(n)
     \/ Fork \/ Commit \/ Discard \/ Save \/ Rewind

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ nextStamp \in 2..(MaxStamp + 1)
    /\ \A n \in Present : br[n].tick \in 0..MaxTick /\ br[n].head \in 0..MaxStamp

(* Every entry any present branch would reuse gives that branch's         *)
(* canonical answer, so every scheduling decision is the canonical one.    *)
ReuseIsCanonical ==
    \A n \in Present, e \in entries :
        Matches(br[n], e) => e.r = Answer(br[n])

=============================================================================
