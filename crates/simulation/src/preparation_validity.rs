//! Witnessed reuse of ordered preparation availability.
//!
//! Derived, bounded and branch local. An entry records that one owner's work
//! was available, together with a witness of every input the eligible check
//! reads. A later boundary reuses that answer only when the complete witness
//! still matches; otherwise it runs the canonical check. Unavailable results
//! are not recorded: they interrupt the work and republish its owner, so their
//! witness could never match again. Debug builds recompute every reused answer
//! and require that it is still available.
//!
//! Only ordinary melee ability work without held item payment, outside plane
//! play, is eligible. Every other plan, reach and payment shape stays on the
//! canonical path until its dependency set is established. The witness:
//!
//! - owner and target: globally unique actor mutation stamps (the frozen plan,
//!   progress, hold, equipment, body, location, combat and creature records),
//!   their actor clocks and frozen bits (time projection and reach gates);
//! - the equipped weapon's item mutation stamp, when a weapon is selected;
//! - the owner's [`SceneWitness`] (eye scene:
//!   world perception, emitters, owner disclosure) and the target's actor scene
//!   witness;
//! - the selected combat actor (scene disclosure for either party);
//! - the World allocation identity (contact frames, body cells, walkability);
//! - the actor visibility epoch (contact endpoints and diagonal occupancy);
//! - with contextual health recovery on either party, the perception revision
//!   and faction hostility (sensed-hostile time projection);
//! - the rules content allocation identity.
//!
//! Stamps and revisions are never reused, and identities hold non-owning
//! references, so a removed or replaced dependency cannot be mistaken for a
//! retained one. Clones copy the table; rewinds restore their own table.
//!
//! Without contextual health recovery, two relaxations keep a witness
//! matching:
//!
//! - **Awareness-only republication.** A party whose stamp changed still
//!   matches when its substance stamp did not: only awareness edits, which
//!   the check never reads, followed. Listeners republish awareness on most
//!   commands. A test replaces either party's awareness, empty or populated,
//!   and requires every canonical answer to stay the same.
//! - **Other clocks.** The check reads clocks only through the time
//!   projection of each party's creature: liveness, build epoch, derived
//!   abilities and a held cost's funding. These change only at the
//!   creature's next scheduled change, and an engagement expiry splits the
//!   projection. Any clock from the record's settlement until the earlier
//!   of the two projects the same facts. A change can pass unsettled, so an
//!   entry keeps that span only when its own clock lies inside it. A
//!   creature that needs no active time is never projected; one that does
//!   but schedules no change proves only its recorded clock. The span is
//!   [`Game::creature_projection_span`], kept beside the projection it
//!   describes, and settlement splits at the same engagement deadline.
//!
//! Contextual recovery reads sensed hostility at the projection's endpoint,
//! so that work matches only exact stamps and clocks. A relaxed match
//! replaces its entry with the current witness, keeping the same interval.
//!
//! # Skipping unchanged owners
//!
//! Reuse still builds a witness for every owner at every pass, and passes
//! run at every boundary. A pass skips an owner outright when the previous
//! pass in this World ended with the owner's check having changed nothing
//! since the last change in that pass, and nothing the check reads has
//! changed since that pass ended:
//!
//! - owner and target records, and the carried weapon: neither actor is
//!   published by the actor ledger, nor carries a changed item;
//! - clocks and frozen bits: the tick is before the owner's recorded bound
//!   and the target not frozen (a frozen target is never available, so it
//!   was not frozen then either). The bound is the earlier of when active
//!   work comes due and when either party's creature projection may change
//!   ([`Game::creature_projection_span`]); a span that proves only its own
//!   clock bounds the proof to that tick. Work whose bound has passed is
//!   visited, in its own region, like changed work;
//! - the owner's eye scene, contact endpoints and diagonal occupancy: no
//!   changed body or ground item lies in a region the owner's recorded
//!   observer footprint can see or sense by local awareness, and World
//!   perception and emitters are unchanged. What the owner hears is left
//!   out: the check never reads it, and hearing reaches through walls and
//!   portals into regions the owner cannot see;
//! - selection, faction hostility and rules content: unchanged;
//! - World allocation: the same World as when that pass ended.
//!
//! The work must also be eligible for witnessed reuse and its owner not
//! displaced; unchanged work before its bound stays not due. Contextual
//! health recovery on either party reads sensed hostility outside the
//! owner's footprint, so that work is always visited.
//! Under these conditions a visit would find the work available and change
//! nothing, so the pass moves on. Debug builds replay every skipped visit on
//! a clone and require that it changes nothing.
//!
//! The record is taken when a pass ends, so its claims describe exactly that
//! publication, and it is dropped when the next pass begins. It never shares
//! the actor table across the writes of a pass.
//!
//! # Visiting only owners with work
//!
//! A pass visits only actors with recorded work, in actor order, from the
//! actor store's preparation-owner index: a visit to any other actor changes
//! nothing. When the previous pass, at this tick or an earlier one, is
//! *settled*, it accounted for every owner with work (it did not stop early)
//! and nothing changed since. A later pass then needs no index: every owner
//! with work now was noted by that pass, was passed over frozen, was carried
//! by it, or changed since. It visits the changed owners with work, the
//! carried and frozen ones, and the noted owners the skip proof does not
//! cover. Each noted owner keeps its target, the stamp its record bore and
//! the tick its proof lasts until, so the proof reads neither actor; only
//! the footprint index, which is derived. Time alone therefore costs a pass
//! only the owners whose bound it reached: a due preparation is region work,
//! visited where it is. After a visit that changes something, the rest of
//! the pass is chosen again from the same record, starting after that owner.
//!
//! The list is one ordered merge of the record's lists and the changed
//! owners. Noted owners are proved in ascending order, so each proof steps
//! forward through the changed owners and the footprint index instead of
//! searching them, and each distinct target, usually one, is checked once.
//! A skipped owner keeps the note it was skipped by. Debug builds compare
//! every list with the owner-by-owner rule.
//!
//! A pass whose own visits changed something still settles. When it ends,
//! its owners noted before a change keep their notes if the pass's changes
//! leave their skip proofs intact. The changed owners still with work, and
//! every owner with work those changes reached, are *carried*: the next
//! pass visits them. Only a pass that stops early, or whose changes the
//! ledgers cannot measure, leaves no settled record.
//!
//! The settlement is world state with recorded readers,
//! [`crate::WorldState::PreparationSettlement`]: a pass that measures from a
//! record reads it, and a transition writes it when it leaves the current
//! record unsettled or changes whether it is settled. So a commit that
//! settles its own work orders no later pass, and a later pass reads only
//! the regions its own changes reach.
use crate::abilities::Plan;
use crate::actor_creatures::ProjectionSpan;
use crate::affected_observers::{AscendingFootprints, ChangeBase, ChangeScope, FootprintView};
use crate::combat::Preparation;
use crate::mutation::MutationStamp;
use crate::observation::{ActorSceneWitness, SceneWitness};
use crate::{ActorId, Game, ItemId};
use std::collections::BTreeSet;
use std::sync::{Arc, Weak};
use tor_world::{CacheCell, SharedIdentity, World};

const MAX_OWNERS: usize = 512;

#[derive(Clone, Default)]
/// Entries are shared: storing one copies only its chunk's handles.
pub(crate) struct PreparationValidity(
    CacheCell<crate::chunked_map::ChunkedMap<ActorId, tor_world::Shared<Entry>>>,
);

#[derive(Clone, Debug)]
struct Party {
    id: ActorId,
    stamp: MutationStamp,
    /// See [`crate::actor_store::ActorStore::substance_stamp`].
    substance: MutationStamp,
    clock: u64,
    /// Clocks at which this record projects the same creature facts. Only
    /// a stored entry's span is consulted; a fresh witness leaves it
    /// unproven until it is stored.
    stable: ProjectionSpan,
    frozen: bool,
}

impl Party {
    /// Whether `later` reads as this party for the eligible check. With
    /// `relaxed`, an awareness-only republication and a later clock within
    /// the record's stable interval are the same party.
    fn matches(&self, later: &Party, relaxed: bool) -> bool {
        if self.frozen != later.frozen {
            return false;
        }
        let same_record =
            self.stamp == later.stamp || (relaxed && self.substance == later.substance);
        same_record && (self.clock == later.clock || (relaxed && self.stable.proves(later.clock)))
    }
}

#[derive(Clone, Debug)]
struct Witness {
    owner: Party,
    target: (ActorId, Party),
    weapon: Option<(ItemId, MutationStamp)>,
    scene: SceneWitness,
    target_scene: ActorSceneWitness,
    selected: Option<ActorId>,
    visibility: u64,
    recovery: Option<(u64, crate::combat::Hostility)>,
}

#[derive(Clone)]
struct Entry {
    witness: Witness,
    world: SharedIdentity<World>,
    content: Weak<crate::creatures::Content>,
}
impl Witness {
    /// Whether `later` proves the same eligible check as this witness. Sensed
    /// hostility can change a contextual recovery's projection without any
    /// new publication, so that work matches only exact stamps and clocks.
    fn matches(&self, later: &Witness) -> bool {
        let relaxed = self.recovery.is_none() && later.recovery.is_none();
        self.owner.matches(&later.owner, relaxed)
            && self.target.0 == later.target.0
            && self.target.1.matches(&later.target.1, relaxed)
            && self.weapon == later.weapon
            && self.scene == later.scene
            && self.target_scene == later.target_scene
            && self.selected == later.selected
            && self.visibility == later.visibility
            && self.recovery == later.recovery
    }

    /// Whether `later` matches with exactly the same stamps and clocks.
    fn exact(&self, later: &Witness) -> bool {
        self.owner.stamp == later.owner.stamp
            && self.owner.clock == later.owner.clock
            && self.target.1.stamp == later.target.1.stamp
            && self.target.1.clock == later.target.1.clock
    }
}

impl Entry {
    fn matches(&self, game: &Game, witness: &Witness) -> bool {
        self.witness.matches(witness)
            && self.world.matches(&game.world)
            && std::ptr::eq(self.content.as_ptr(), std::sync::Arc::as_ptr(&game.content))
    }
}

/// Where one ordered pass ended, and the owners whose visit after its last
/// change changed nothing.
#[derive(Debug)]
struct PreparationPass {
    tick: u64,
    world: SharedIdentity<World>,
    base: ChangeBase,
    /// Whether the pass visited or skipped every preparation owner and no
    /// visit changed anything: then every owner with work was noted here.
    complete: bool,
    /// Ascending, as passes visit owners in actor order. Includes skipped
    /// owners: a skip proves their visit would have changed nothing. Each
    /// carries what its skip proof needs, recorded when it was visited.
    unchanged: Vec<(ActorId, Option<Waiting>)>,
    /// Owners the pass passed over because they were frozen, ascending.
    frozen: Vec<ActorId>,
    /// Owners the next pass visits whatever changes: work its own changes
    /// reached, or gave, without a later visit. Ascending.
    carried: Vec<ActorId>,
}

impl PreparationPass {
    /// The noted owners after `after`, ascending.
    fn unchanged_after(&self, after: Option<ActorId>) -> &[(ActorId, Option<Waiting>)] {
        &self.unchanged[after_index(&self.unchanged, after, |(owner, _)| *owner)..]
    }
}

/// The index of the first of `ascending` after `after`.
fn after_index<T>(ascending: &[T], after: Option<ActorId>, key: impl Fn(&T) -> ActorId) -> usize {
    after.map_or(0, |after| {
        ascending.partition_point(|item| key(item) <= after)
    })
}

/// Work that stays waiting while its owner, its target and the owner's
/// footprint are unchanged, until the tick `until`:
/// [`Game::waiting_preparation_target`] when the owner's record bore
/// `stamp`. See [`Game::preparation_waits_until`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Waiting {
    target: ActorId,
    stamp: MutationStamp,
    until: u64,
}

/// The latest preparation pass of this game. A derived witness: shared by
/// clones, never saved or compared as state.
#[derive(Clone, Debug, Default)]
pub(crate) struct PreparationPasses(Option<Arc<PreparationPass>>);

/// Skip proofs for one ordered pass, against the previous pass in this World.
pub(crate) struct PreparationSkips {
    previous: Option<Arc<PreparationPass>>,
    /// Where this pass began: the changes its own visits made are measured
    /// from here.
    start: ChangeBase,
    complete: bool,
    /// Owners whose visit changed nothing since this pass's last change.
    unchanged: Vec<(ActorId, Option<Waiting>)>,
    /// Owners whose visit changed nothing, noted before a later visit in
    /// this pass changed something.
    superseded: Vec<(ActorId, Option<Waiting>)>,
    /// Owners whose visit changed something.
    changed: Vec<ActorId>,
    frozen: Vec<ActorId>,
}

impl PreparationSkips {
    /// Record that a skipped owner's visit would have changed nothing; it
    /// keeps the proof it was skipped by.
    pub(crate) fn note_skipped(&mut self, owner: ActorId, waiting: Waiting) {
        self.unchanged.push((owner, Some(waiting)));
    }

    /// Record that a frozen owner was passed over.
    pub(crate) fn note_frozen(&mut self, owner: ActorId) {
        self.frozen.push(owner);
    }

    /// A visit changed something, which may reach owners noted earlier in
    /// the pass. Their notes are checked against this pass's changes when
    /// it finishes.
    pub(crate) fn note_changed(&mut self, owner: ActorId) {
        self.superseded.append(&mut self.unchanged);
        self.changed.push(owner);
    }

    /// The pass stopped before its last owner.
    pub(crate) fn note_stopped(&mut self) {
        self.complete = false;
    }
}

/// One owner of an ordered pass, and the noted work the skip proof covers,
/// if it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) owner: ActorId,
    pub(crate) skip: Option<Waiting>,
}

/// The skip proof of [`Game::waiting_unaffected`] for owners asked about in
/// ascending order: membership and footprints are found by stepping
/// forward, not by searches, and each distinct target is checked once.
struct AscendingSkips<'a, 'v> {
    game: &'a Game,
    changes: &'a ChangeScope,
    observers: std::iter::Peekable<std::collections::btree_set::Iter<'a, ActorId>>,
    footprints: AscendingFootprints<'v, 'v>,
    /// The last target asked about, and whether it is unchanged and not
    /// frozen. Most noted work aims at one target.
    target: Option<(ActorId, bool)>,
    #[cfg(debug_assertions)]
    view: &'v FootprintView<'v>,
}

impl<'a, 'v> AscendingSkips<'a, 'v> {
    fn new(game: &'a Game, changes: &'a ChangeScope, view: &'v FootprintView<'v>) -> Self {
        Self {
            game,
            changes,
            observers: changes.observers.iter().peekable(),
            footprints: view.ascending(),
            target: None,
            #[cfg(debug_assertions)]
            view,
        }
    }

    /// Whether `owner` changed since the measured pass; `owner` must not
    /// precede the last one asked about.
    fn changed(&mut self, owner: ActorId) -> bool {
        while self.observers.next_if(|other| **other < owner).is_some() {}
        self.observers.peek() == Some(&&owner)
    }

    /// [`Game::waiting_unaffected`]; `owner` must not precede the last one
    /// asked about.
    fn covers(&mut self, owner: ActorId, waiting: Waiting) -> bool {
        let game = self.game;
        let covered = game.tick < waiting.until
            && !self.changed(owner)
            && self.target_unaffected(waiting.target)
            && (game.physics.displaced.is_empty() || !game.physics.displaced.contains(&owner))
            && self
                .footprints
                .unreached(owner, waiting.stamp, &self.changes.regions);
        #[cfg(debug_assertions)]
        debug_assert_eq!(
            covered,
            game.waiting_unaffected(owner, waiting, self.changes, self.view),
            "ascending skip proof is canonical for {owner:?}"
        );
        covered
    }

    fn target_unaffected(&mut self, target: ActorId) -> bool {
        match self.target {
            Some((last, unaffected)) if last == target => unaffected,
            _ => {
                let unaffected =
                    !self.changes.observers.contains(&target) && !self.game.actor_frozen(target);
                self.target = Some((target, unaffected));
                unaffected
            }
        }
    }
}

/// What the eligible check reads, named before any witness is captured.
struct Scope {
    owner: ActorId,
    target: ActorId,
    weapon: Option<ItemId>,
}

impl Game {
    /// Ordered resolution's availability check. Equal to
    /// [`Game::preparation_still_available`] with no supplied sight.
    pub(crate) fn witnessed_preparation_availability(
        &self,
        owner: ActorId,
        preparation: &Preparation,
    ) -> crate::abilities::PreparationAvailability {
        use crate::abilities::PreparationAvailability::Available;
        let Some(witness) = self
            .preparation_validity_scope(owner, preparation)
            .and_then(|scope| self.preparation_validity_witness(&scope))
        else {
            return self.preparation_availability(preparation, None);
        };
        // A matching entry records an available result.
        let reused = self
            .preparation_validity
            .0
            .lock()
            .get(&owner)
            .filter(|entry| entry.matches(self, &witness))
            .map(|entry| {
                let stored = &entry.witness;
                (
                    stored.exact(&witness),
                    stored.owner.stable,
                    stored.target.1.stable,
                )
            });
        if let Some((exact, owner_stable, target_stable)) = reused {
            crate::diagnostics::preparation_validation_reuse();
            if !exact {
                // Later stamps then match exactly. Equal substance keeps the
                // stored intervals, which are not computed again.
                let mut renewed = witness.clone();
                renewed.owner.stable = owner_stable;
                renewed.target.1.stable = target_stable;
                self.store_preparation_validity(
                    owner,
                    Entry {
                        witness: renewed,
                        world: self.world.weak_identity(),
                        content: std::sync::Arc::downgrade(&self.content),
                    },
                );
            }
            #[cfg(debug_assertions)]
            assert!(
                self.preparation_still_available(preparation, None),
                "witnessed preparation availability diverged for {owner:?}: {witness:?}"
            );
            return Available;
        }
        let availability = self.preparation_availability(preparation, None);
        if availability != Available {
            return availability;
        }
        let mut witness = witness;
        for party in [&mut witness.owner, &mut witness.target.1] {
            party.stable = self.creature_projection_span(party.id);
        }
        self.store_preparation_validity(
            owner,
            Entry {
                witness,
                world: self.world.weak_identity(),
                content: std::sync::Arc::downgrade(&self.content),
            },
        );
        Available
    }

    /// Exhaustive matching makes every new plan or reach kind choose explicitly.
    fn preparation_validity_scope(
        &self,
        owner: ActorId,
        preparation: &Preparation,
    ) -> Option<Scope> {
        // The stamp proves the owner's record, so the work must be that record's.
        let recorded = self.preparation(owner)?;
        if !std::ptr::eq(recorded, preparation) {
            return None;
        }
        self.recorded_preparation_scope(owner, preparation)
    }

    /// [`Self::preparation_validity_scope`] for `owner`'s own recorded work.
    fn recorded_preparation_scope(
        &self,
        owner: ActorId,
        preparation: &Preparation,
    ) -> Option<Scope> {
        let ability = match &preparation.plan {
            Plan::Ability(ability) => ability,
            Plan::Ray(_)
            | Plan::Projectile(_)
            | Plan::Escape(_)
            | Plan::Respec(_)
            | Plan::Equip { .. }
            | Plan::Unequip { .. }
            | Plan::Ignite { .. }
            | Plan::Extinguish { .. }
            | Plan::Read { .. }
            | Plan::Zap { .. }
            | Plan::Drink { .. }
            | Plan::Eat { .. } => return None,
        };
        match ability.reach {
            crate::rules::Reach::Melee => {}
            crate::rules::Reach::Projectile
            | crate::rules::Reach::Sight { .. }
            | crate::rules::Reach::MutualSight { .. }
            | crate::rules::Reach::UntilObstruction
            | crate::rules::Reach::SelfOnly
            | crate::rules::Reach::SelfOrAlly { .. } => return None,
        }
        let weapon = match &ability.weapon {
            crate::abilities::FrozenWeaponSelection::Equipped { item, .. } => Some(*item),
            crate::abilities::FrozenWeaponSelection::Unselected
            | crate::abilities::FrozenWeaponSelection::Natural => None,
        };
        (ability.actor == owner
            && preparation.item_payment.refs().is_empty()
            && self.planes.is_none())
        .then_some(Scope {
            owner,
            target: ability.target,
            weapon,
        })
    }

    fn preparation_validity_witness(&self, scope: &Scope) -> Option<Witness> {
        let party = |id: ActorId| {
            Some(Party {
                id,
                stamp: self.actors.mutation_stamp(&id)?,
                substance: self.actors.substance_stamp(&id)?,
                stable: ProjectionSpan::AtClock,
                clock: self.actor_clock(id),
                frozen: self.actor_frozen(id),
            })
        };
        let weapon = match scope.weapon {
            Some(item) => Some((item, self.items.mutation_stamp(&item)?)),
            None => None,
        };
        Some(Witness {
            owner: party(scope.owner)?,
            target: (scope.target, party(scope.target)?),
            weapon,
            scene: self.scene_witness(scope.owner).ok()?,
            target_scene: self.actor_scene_witness(scope.target).ok()?,
            selected: self.combat.selected,
            visibility: self.actors.visibility_epoch(),
            recovery: (self.contextual_health_recovery(scope.owner)
                || self.contextual_health_recovery(scope.target))
            .then(|| {
                (
                    self.actors.perception_revision(),
                    self.combat.hostility.clone(),
                )
            }),
        })
    }

    /// Whether `id`'s time projection depends on sensed hostility.
    fn contextual_health_recovery(&self, id: ActorId) -> bool {
        self.actors
            .get(&id)
            .is_some_and(actor_contextual_health_recovery)
    }

    /// Begin an ordered pass, measured against the previous pass when it
    /// ended in this World, at this tick or before. Its skips rely on that
    /// pass having left its owners settled, so they read that settlement.
    pub(crate) fn begin_preparation_pass(&mut self) -> PreparationSkips {
        let previous = self
            .lifecycle
            .preparation_passes
            .0
            .take()
            .filter(|pass| pass.tick <= self.tick && pass.world.matches(&self.world));
        if previous.is_some() {
            crate::read_set::world(crate::WorldState::PreparationSettlement);
        }
        PreparationSkips {
            previous,
            start: self.change_base(),
            complete: true,
            unchanged: Vec::new(),
            superseded: Vec::new(),
            changed: Vec::new(),
            frozen: Vec::new(),
        }
    }

    /// Record that `owner`'s visit changed nothing, with what a later skip
    /// proof needs from its record.
    pub(crate) fn note_preparation_unchanged(&self, skips: &mut PreparationSkips, owner: ActorId) {
        let waiting = self.waiting_preparation_target(owner).and_then(|target| {
            Some(Waiting {
                target,
                stamp: self.actors.mutation_stamp(&owner)?,
                until: self.preparation_waits_until(owner, target)?,
            })
        });
        skips.unchanged.push((owner, waiting));
    }

    /// Keep this completed pass for the next one. An owner noted before a
    /// later visit changed something keeps its note when the pass's own
    /// changes leave its skip proof intact; the next pass visits it, and
    /// every owner those changes reached with work, otherwise.
    pub(crate) fn finish_preparation_pass(&mut self, mut skips: PreparationSkips) {
        let mut carried = Vec::new();
        if skips.complete && !skips.changed.is_empty() {
            match self.changes_since_base(&skips.start, []) {
                Some(changes) => {
                    let view = self.footprint_view();
                    let mut kept = Vec::new();
                    for (owner, waiting) in std::mem::take(&mut skips.superseded) {
                        match waiting {
                            Some(waiting)
                                if self.waiting_unaffected(owner, waiting, &changes, &view) =>
                            {
                                kept.push((owner, Some(waiting)));
                            }
                            _ => carried.push(owner),
                        }
                    }
                    drop(view);
                    let noted: BTreeSet<ActorId> = kept
                        .iter()
                        .chain(&skips.unchanged)
                        .map(|(owner, _)| *owner)
                        .collect();
                    carried.extend(
                        skips
                            .changed
                            .iter()
                            .copied()
                            .filter(|owner| self.preparation(*owner).is_some()),
                    );
                    carried.extend(changes.observers.iter().copied().filter(|owner| {
                        !noted.contains(owner)
                            && skips.frozen.binary_search(owner).is_err()
                            && self.preparation(*owner).is_some()
                    }));
                    kept.append(&mut skips.unchanged);
                    kept.sort_by_key(|(owner, _)| *owner);
                    kept.dedup_by_key(|(owner, _)| *owner);
                    skips.unchanged = kept;
                    carried.sort();
                    carried.dedup();
                    carried.retain(|owner| {
                        skips
                            .unchanged
                            .binary_search_by_key(owner, |(id, _)| *id)
                            .is_err()
                    });
                }
                None => skips.complete = false,
            }
        }
        let pass = PreparationPass {
            tick: self.tick,
            world: self.world.weak_identity(),
            base: self.change_base(),
            complete: skips.complete,
            unchanged: skips.unchanged,
            frozen: skips.frozen,
            carried,
        };
        *self.lifecycle.preparation_passes = PreparationPasses(Some(Arc::new(pass)));
    }

    /// Whether the latest pass ran in this World, no later than this tick:
    /// the record a later pass measures from, and if so whether it settled
    /// every preparation owner with nothing changed since. A settled record
    /// lets that later pass visit only owners its own transition's changes
    /// reach. A transition that leaves an unsettled record, or changes its
    /// settlement, writes [`crate::WorldState::PreparationSettlement`].
    pub(crate) fn preparations_settled(&self) -> Option<bool> {
        let pass = self
            .lifecycle
            .preparation_passes
            .0
            .as_ref()
            .filter(|pass| pass.tick <= self.tick && pass.world.matches(&self.world))?;
        Some(crate::read_set::unrecorded(|| {
            pass.complete
                && self
                    .changes_since_base(&pass.base, [])
                    .is_some_and(|changes| {
                        changes.observers.is_empty() && changes.regions.is_empty()
                    })
        }))
    }

    /// The owners an ordered pass visits after `after`, ascending; see the
    /// module documentation.
    pub(crate) fn preparation_candidates(
        &self,
        skips: &PreparationSkips,
        after: Option<ActorId>,
    ) -> Vec<Candidate> {
        let previous = skips.previous.as_deref();
        let changes = previous.and_then(|pass| self.changes_since_base(&pass.base, []));
        let candidates = match (previous, &changes) {
            (Some(pass), Some(changes)) if pass.complete => {
                self.settled_candidates(pass, changes, after)
            }
            _ => self.scanned_candidates(previous.zip(changes.as_ref()), after),
        };
        #[cfg(debug_assertions)]
        crate::read_set::unrecorded(|| {
            crate::diagnostics::uncounted(|| {
                assert_eq!(
                    candidates,
                    self.canonical_preparation_candidates(previous, changes.as_ref(), after),
                    "ordered preparation candidates are canonical"
                );
                for owner in self.actors.preparation_owners() {
                    assert!(
                        after.is_some_and(|after| owner <= after)
                            || candidates.iter().any(|candidate| candidate.owner == owner),
                        "a preparation owner is missing from its pass: {owner:?}"
                    );
                }
            })
        });
        candidates
    }

    /// The candidates after a settled pass: every owner with work now
    /// either had it then, and was noted, frozen or carried, or changed
    /// since. One ordered merge of those lists; a noted owner that changed
    /// is visited only if it still has work.
    fn settled_candidates(
        &self,
        pass: &PreparationPass,
        changes: &ChangeScope,
        after: Option<ActorId>,
    ) -> Vec<Candidate> {
        let later = |owner: &ActorId| after.is_none_or(|after| *owner > after);
        // Owners visited whatever the proof says: few, merged by a sort.
        let mut visited: Vec<ActorId> = changes
            .observers
            .iter()
            .copied()
            .filter(|owner| later(owner) && self.preparation(*owner).is_some())
            .chain(
                pass.frozen[after_index(&pass.frozen, after, |owner| *owner)..]
                    .iter()
                    .copied(),
            )
            .chain(
                pass.carried[after_index(&pass.carried, after, |owner| *owner)..]
                    .iter()
                    .copied(),
            )
            .collect();
        visited.sort_unstable();
        visited.dedup();
        let noted = pass.unchanged_after(after);
        let mut candidates = Vec::with_capacity(noted.len() + visited.len());
        let view = self.footprint_view();
        let mut proof = AscendingSkips::new(self, changes, &view);
        let mut visited = visited.into_iter().peekable();
        for &(owner, waiting) in noted {
            while let Some(earlier) = visited.next_if(|other| *other < owner) {
                candidates.push(Candidate {
                    owner: earlier,
                    skip: None,
                });
            }
            if visited.next_if_eq(&owner).is_some() {
                candidates.push(Candidate { owner, skip: None });
            } else if !proof.changed(owner) {
                candidates.push(Candidate {
                    owner,
                    skip: waiting.filter(|waiting| proof.covers(owner, *waiting)),
                });
            }
        }
        candidates.extend(visited.map(|owner| Candidate { owner, skip: None }));
        candidates
    }

    /// The candidates from the preparation-owner index, when no settled
    /// pass accounts for them. `measured` is the previous pass and the
    /// changes since it, when the ledgers connect them: its noted owners
    /// keep their skip proofs.
    fn scanned_candidates(
        &self,
        measured: Option<(&PreparationPass, &ChangeScope)>,
        after: Option<ActorId>,
    ) -> Vec<Candidate> {
        let owners = self
            .actors
            .preparation_owners()
            .filter(|owner| after.is_none_or(|after| *owner > after));
        let Some((pass, changes)) = measured else {
            return owners
                .map(|owner| Candidate { owner, skip: None })
                .collect();
        };
        let view = self.footprint_view();
        let mut proof = AscendingSkips::new(self, changes, &view);
        let mut noted = pass.unchanged_after(after).iter().peekable();
        owners
            .map(|owner| {
                while noted.next_if(|(other, _)| *other < owner).is_some() {}
                let skip = noted
                    .next_if(|(other, _)| *other == owner)
                    .and_then(|(_, waiting)| *waiting)
                    .filter(|waiting| proof.covers(owner, *waiting));
                Candidate { owner, skip }
            })
            .collect()
    }

    /// The candidate rule of the module documentation, owner by owner,
    /// that debug builds compare the ordered merges with.
    #[cfg(debug_assertions)]
    fn canonical_preparation_candidates(
        &self,
        previous: Option<&PreparationPass>,
        changes: Option<&ChangeScope>,
        after: Option<ActorId>,
    ) -> Vec<Candidate> {
        let later = |owner: &ActorId| after.is_none_or(|after| *owner > after);
        let view = self.footprint_view();
        let skip = |owner: ActorId| {
            let (pass, changes) = previous.zip(changes)?;
            let index = pass
                .unchanged
                .binary_search_by_key(&owner, |(id, _)| *id)
                .ok()?;
            pass.unchanged[index]
                .1
                .filter(|waiting| self.waiting_unaffected(owner, *waiting, changes, &view))
        };
        let mut owners: std::collections::BTreeMap<ActorId, Option<Waiting>> =
            match (previous, changes) {
                (Some(pass), Some(changes)) if pass.complete => {
                    let mut owners: std::collections::BTreeMap<_, _> = changes
                        .observers
                        .iter()
                        .copied()
                        .filter(|owner| self.preparation(*owner).is_some())
                        .map(|owner| (owner, None))
                        .collect();
                    for &(owner, _) in &pass.unchanged {
                        if !changes.observers.contains(&owner) {
                            owners.insert(owner, skip(owner));
                        }
                    }
                    for &owner in pass.frozen.iter().chain(&pass.carried) {
                        owners.insert(owner, None);
                    }
                    owners
                }
                _ => self
                    .actors
                    .preparation_owners()
                    .map(|owner| (owner, skip(owner)))
                    .collect(),
            };
        owners.retain(|owner, _| later(owner));
        owners
            .into_iter()
            .map(|(owner, skip)| Candidate { owner, skip })
            .collect()
    }

    /// Whether `owner`'s noted work is still waiting after `changes`: the
    /// skip proof of the module documentation.
    fn waiting_unaffected(
        &self,
        owner: ActorId,
        waiting: Waiting,
        changes: &ChangeScope,
        view: &FootprintView<'_>,
    ) -> bool {
        // Unchanged owner and target records keep the work's plan,
        // eligibility and contextual recovery as they were recorded.
        self.tick < waiting.until
            && !changes.observers.contains(&owner)
            && !changes.observers.contains(&waiting.target)
            && !self.physics.displaced.contains(&owner)
            && !self.actor_frozen(waiting.target)
            && view.unreached(owner, waiting.stamp, &changes.regions)
    }

    /// The first tick at which `owner`'s waiting work, aimed at `target`,
    /// may need a visit with its inputs otherwise unchanged. Before it, the
    /// work is not yet due, and the eligible check's only reads of time,
    /// each party's creature projection, stay as they are now: see
    /// [`Game::creature_projection_span`]. A span that proves only the
    /// current clock gives the next tick.
    fn preparation_waits_until(&self, owner: ActorId, target: ActorId) -> Option<u64> {
        let preparation = self.preparation(owner)?;
        let mut until = if preparation.active {
            preparation.started.checked_add(preparation.remaining)?
        } else {
            u64::MAX
        };
        for party in [owner, target] {
            until = until.min(match self.creature_projection_span(party) {
                ProjectionSpan::Always => u64::MAX,
                ProjectionSpan::Within { end, .. } => end,
                ProjectionSpan::AtClock => self.actor_clock(party).checked_add(1)?,
            });
        }
        Some(until)
    }

    /// The target of `owner`'s work, when that work stays waiting for as
    /// long as the inputs of its eligible check are unchanged, before the
    /// tick [`Game::preparation_waits_until`] gives.
    fn waiting_preparation_target(&self, owner: ActorId) -> Option<ActorId> {
        // One lookup of the owner serves its record, scope and recovery.
        let actor = self.actors.get(&owner)?;
        let preparation = actor.pending.as_ref()?;
        let target = self.recorded_preparation_scope(owner, preparation)?.target;
        (!self.physics.displaced.contains(&owner)
            && !self.actor_frozen(target)
            && !actor_contextual_health_recovery(actor)
            && !self.contextual_health_recovery(target))
        .then_some(target)
    }

    fn store_preparation_validity(&self, owner: ActorId, entry: Entry) {
        let mut rows = self.preparation_validity.0.lock();
        if rows.len() >= MAX_OWNERS && !rows.contains_key(&owner) {
            rows.pop_first();
        }
        rows.insert(owner, tor_world::Shared::new(entry));
    }
}

fn actor_contextual_health_recovery(actor: &crate::Actor) -> bool {
    actor
        .combat
        .as_ref()
        .is_some_and(|combat| combat.creature().derived().contextual_health_recovery())
}

#[cfg(test)]
mod tests {
    use super::Party;
    use crate::actor_creatures::ProjectionSpan;
    use crate::mutation::fresh_stamp;
    use crate::ActorId;

    fn party(stable: ProjectionSpan) -> Party {
        let stamp = fresh_stamp();
        Party {
            id: ActorId(1),
            stamp,
            substance: stamp,
            clock: 10,
            stable,
            frozen: false,
        }
    }

    fn at(stored: &Party, clock: u64) -> Party {
        Party {
            clock,
            ..stored.clone()
        }
    }

    #[test]
    fn each_stability_proves_its_own_clocks() {
        let within = party(ProjectionSpan::Within { since: 5, end: 20 });
        let cases = [
            (
                party(ProjectionSpan::AtClock),
                vec![(10, true), (11, false), (9, false)],
            ),
            (
                party(ProjectionSpan::Always),
                vec![(0, true), (10, true), (1_000, true)],
            ),
            (
                within,
                vec![(4, false), (5, true), (10, true), (19, true), (20, false)],
            ),
        ];
        for (stored, clocks) in cases {
            for (clock, expected) in clocks {
                assert_eq!(
                    stored.matches(&at(&stored, clock), true),
                    expected,
                    "{:?} at {clock}",
                    stored.stable
                );
                assert_eq!(
                    stored.matches(&at(&stored, clock), false),
                    clock == stored.clock,
                    "exact matching ignores {:?}",
                    stored.stable
                );
            }
        }
    }

    #[test]
    fn only_a_relaxed_match_accepts_the_same_substance() {
        let stored = party(ProjectionSpan::Always);
        let aware = Party {
            stamp: fresh_stamp(),
            ..stored.clone()
        };
        assert!(stored.matches(&aware, true));
        assert!(!stored.matches(&aware, false));
        let changed = Party {
            substance: aware.stamp,
            ..aware.clone()
        };
        assert!(!stored.matches(&changed, true));
        let frozen = Party {
            frozen: true,
            ..stored.clone()
        };
        assert!(!stored.matches(&frozen, true));
    }
}
