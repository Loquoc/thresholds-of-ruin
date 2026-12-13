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
//!   commands.
//! - **Other clocks.** The check reads clocks only through the time
//!   projection of each party's creature: liveness, build epoch, derived
//!   abilities and a held cost's funding. These change only at the
//!   creature's next scheduled change, and an engagement expiry splits the
//!   projection. Any clock from the record's settlement until the earlier
//!   of the two projects the same facts. A change can pass unsettled, so an
//!   entry keeps that span only when its own clock lies inside it. A
//!   creature that needs no active time is never projected; one that does
//!   but schedules no change proves only its recorded clock.
//!
//! Contextual recovery reads sensed hostility at the projection's endpoint,
//! so that work matches only exact stamps and clocks. A relaxed match
//! replaces its entry with the current witness, keeping the same interval.
//!
//! # Skipping unchanged owners
//!
//! Reuse still builds a witness for every owner at every pass, and several
//! passes run within one tick. A pass skips an owner outright when the
//! previous pass at this tick ended with the owner's check having changed
//! nothing since the last change in that pass, and nothing the check reads
//! has changed since that pass ended:
//!
//! - owner and target records, and the carried weapon: neither actor is
//!   published by the actor ledger, nor carries a changed item;
//! - clocks and frozen bits: the tick is unchanged and the target not frozen
//!   (a frozen target is never available, so it was not frozen then either);
//! - the owner's eye scene, contact endpoints and diagonal occupancy: no
//!   changed body or ground item lies in the owner's recorded observer
//!   footprint, and World perception and emitters are unchanged;
//! - selection, faction hostility and rules content: unchanged;
//! - World allocation: the same World as when that pass ended.
//!
//! The work must also be eligible for witnessed reuse and its owner not
//! displaced; unchanged work at an unchanged tick stays not due. Contextual health recovery on either party reads sensed
//! hostility outside the owner's footprint, so that work is always visited.
//! Under these conditions a visit would find the work available and change
//! nothing, so the pass moves on. Debug builds replay every skipped visit on
//! a clone and require that it changes nothing.
//!
//! The record is taken when a pass ends, so its claims describe exactly that
//! publication, and it is dropped when the next pass begins. It never shares
//! the actor table across the writes of a pass.
use crate::abilities::Plan;
use crate::affected_observers::ChangeBase;
use crate::combat::Preparation;
use crate::mutation::MutationStamp;
use crate::observation::{ActorSceneWitness, SceneWitness};
use crate::{Actor, ActorId, Game, ItemId};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};
use tor_world::{CacheCell, Shared, SharedIdentity, World};

const MAX_OWNERS: usize = 512;

#[derive(Clone, Default)]
pub(crate) struct PreparationValidity(CacheCell<Shared<BTreeMap<ActorId, Entry>>>);

#[derive(Clone, Debug)]
struct Party {
    id: ActorId,
    stamp: MutationStamp,
    /// See [`crate::actor_store::ActorStore::substance_stamp`].
    substance: MutationStamp,
    clock: u64,
    /// Clocks at which this record projects the same creature facts. Only
    /// a stored entry's interval is consulted; a fresh witness leaves it
    /// unproven until it is stored.
    stable: Stability,
    frozen: bool,
}

/// How far a record's time projection keeps every creature fact the
/// eligible check reads: liveness, build epoch, derived abilities and the
/// funding of a held cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stability {
    /// The projection is the stored creature at every clock.
    Always,
    /// From the record's settlement until, not including, its next
    /// creature change or engagement expiry. Only stored when the recorded
    /// clock lies inside it.
    Within { since: u64, end: u64 },
    /// Only the recorded clock is proven.
    AtClock,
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
        same_record
            && (self.clock == later.clock
                || (relaxed
                    && match self.stable {
                        Stability::Always => true,
                        Stability::Within { since, end } => (since..end).contains(&later.clock),
                        Stability::AtClock => false,
                    }))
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

impl Actor {
    /// See [`Stability`]. A creature that needs no active time is borrowed
    /// unprojected; otherwise its next change bounds the interval, and so
    /// does a personal engagement whose expiry splits the projection. A
    /// `clock` outside the interval, past an unsettled change, proves only
    /// itself.
    fn projection_stability(&self, clock: u64) -> Stability {
        let Some(combat) = self.combat.as_ref() else {
            return Stability::Always;
        };
        let creature = combat.creature();
        if !creature.needs_active_time() {
            return Stability::Always;
        }
        let Some(change) = creature
            .next_change_in()
            .and_then(|ticks| self.active_since.checked_add(ticks))
        else {
            return Stability::AtClock;
        };
        let expiry = self.behavior.engagement.map(|entry| {
            entry
                .last_seen
                .saturating_add(creature.derived().behavior.memory_ticks)
        });
        let since = self.active_since;
        let end = expiry.map_or(change, |expiry| change.min(expiry));
        if (since..end).contains(&clock) {
            Stability::Within { since, end }
        } else {
            Stability::AtClock
        }
    }
}

/// Where one ordered pass ended, and the owners whose visit after its last
/// change changed nothing.
#[derive(Debug)]
struct PreparationPass {
    tick: u64,
    world: SharedIdentity<World>,
    base: ChangeBase,
    /// Ascending, as passes visit owners in actor order. Includes skipped
    /// owners: a skip proves their visit would have changed nothing.
    unchanged: Vec<ActorId>,
}

/// The latest preparation pass of this game. A derived witness: shared by
/// clones, never saved or compared as state.
#[derive(Clone, Debug, Default)]
pub(crate) struct PreparationPasses(Option<Arc<PreparationPass>>);

/// Skip proofs for one ordered pass, against the previous pass at this tick.
pub(crate) struct PreparationSkips {
    previous: Option<Arc<PreparationPass>>,
    /// Owners nothing has reached since the previous pass. Measured when
    /// first needed and again after any visit that may have changed the game.
    unaffected: Option<BTreeSet<ActorId>>,
    /// Owners whose visit changed nothing since this pass's last change.
    unchanged: Vec<ActorId>,
}

impl PreparationSkips {
    /// Record that `owner`'s visit changed nothing, or was skipped.
    pub(crate) fn note_unchanged(&mut self, owner: ActorId) {
        self.unchanged.push(owner);
    }

    /// A visit may have changed anything: earlier owners may no longer be
    /// unchanged, and measured changes are stale.
    pub(crate) fn note_changed(&mut self) {
        self.unchanged.clear();
        self.unaffected = None;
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
            if let Some(actor) = self.actors.get(&party.id) {
                party.stable = actor.projection_stability(party.clock);
            }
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
                stable: Stability::AtClock,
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
    /// ended at this tick in this World.
    pub(crate) fn begin_preparation_pass(&mut self) -> PreparationSkips {
        let previous = self
            .lifecycle
            .preparation_passes
            .0
            .take()
            .filter(|pass| pass.tick == self.tick && pass.world.matches(&self.world));
        PreparationSkips {
            previous,
            unaffected: None,
            unchanged: Vec::new(),
        }
    }

    /// Keep this completed pass for the next one.
    pub(crate) fn finish_preparation_pass(&mut self, skips: PreparationSkips) {
        let pass = PreparationPass {
            tick: self.tick,
            world: self.world.weak_identity(),
            base: self.change_base(),
            unchanged: skips.unchanged,
        };
        *self.lifecycle.preparation_passes = PreparationPasses(Some(Arc::new(pass)));
    }

    /// Whether visiting `owner` now provably changes nothing; see the module
    /// documentation.
    pub(crate) fn preparation_visit_unneeded(
        &self,
        skips: &mut PreparationSkips,
        owner: ActorId,
    ) -> bool {
        let Some(previous) = &skips.previous else {
            return false;
        };
        skips
            .unaffected
            .get_or_insert_with(|| self.preparation_owners_unaffected(previous))
            .contains(&owner)
    }

    fn preparation_owners_unaffected(&self, previous: &PreparationPass) -> BTreeSet<ActorId> {
        let Some(changes) = self.changes_since_base(&previous.base, []) else {
            return BTreeSet::new();
        };
        let waiting = previous.unchanged.iter().copied().filter(|&owner| {
            self.waiting_preparation_target(owner)
                .is_some_and(|target| !changes.observers.contains(&target))
        });
        // A changed owner, carrier or selection fails the footprint's own
        // stamp, body region or selection check.
        self.footprint_view()
            .excluded(waiting, &changes.regions)
            .iter()
            .collect()
    }

    /// The target of `owner`'s work, when that work stays waiting for as
    /// long as the inputs of its eligible check are unchanged. Its due time
    /// is part of the owner's record, so it stays not due at this tick.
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
        rows.insert(owner, entry);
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
    use super::{Party, Stability};
    use crate::mutation::fresh_stamp;
    use crate::ActorId;

    fn party(stable: Stability) -> Party {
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
        let within = party(Stability::Within { since: 5, end: 20 });
        let cases = [
            (
                party(Stability::AtClock),
                vec![(10, true), (11, false), (9, false)],
            ),
            (
                party(Stability::Always),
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
        let stored = party(Stability::Always);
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
