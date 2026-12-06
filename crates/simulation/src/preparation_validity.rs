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
use crate::{ActorId, Game, ItemId};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, Weak};
use tor_world::{Shared, SharedIdentity, World};

const MAX_OWNERS: usize = 512;

#[derive(Default)]
pub(crate) struct PreparationValidity(Mutex<Shared<BTreeMap<ActorId, Entry>>>);
impl Clone for PreparationValidity {
    fn clone(&self) -> Self {
        Self(Mutex::new(
            self.0.lock().expect("preparation validity").clone(),
        ))
    }
}
impl std::fmt::Debug for PreparationValidity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparationValidity")
            .field(
                "owners",
                &self.0.lock().expect("preparation validity").len(),
            )
            .finish()
    }
}
impl PartialEq for PreparationValidity {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for PreparationValidity {}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Party {
    stamp: MutationStamp,
    clock: u64,
    frozen: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Witness {
    owner: Party,
    target: (ActorId, Party),
    weapon: Option<(ItemId, MutationStamp)>,
    scene: SceneWitness,
    target_scene: ActorSceneWitness,
    selected: Option<ActorId>,
    visibility: u64,
    recovery: Option<(u64, BTreeMap<String, BTreeSet<String>>)>,
}

#[derive(Clone)]
struct Entry {
    witness: Witness,
    world: SharedIdentity<World>,
    content: Weak<crate::creatures::Content>,
}
impl Entry {
    fn matches(&self, game: &Game, witness: &Witness) -> bool {
        self.witness == *witness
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
    /// Ascending, as passes visit owners in actor order. Includes skipped
    /// owners: a skip proves their visit would have changed nothing.
    unchanged: Vec<ActorId>,
}

/// The latest preparation pass of this game. A derived witness: shared by
/// clones, never saved or compared as state.
#[derive(Clone, Debug, Default)]
pub(crate) struct PreparationPasses(Option<Arc<PreparationPass>>);
impl PartialEq for PreparationPasses {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for PreparationPasses {}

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
    pub(crate) fn witnessed_preparation_still_available(
        &self,
        owner: ActorId,
        preparation: &Preparation,
    ) -> bool {
        let Some(witness) = self
            .preparation_validity_scope(owner, preparation)
            .and_then(|scope| self.preparation_validity_witness(&scope))
        else {
            return self.preparation_still_available(preparation, None);
        };
        // A matching entry records an available result.
        let reused = self
            .preparation_validity
            .0
            .lock()
            .expect("preparation validity")
            .get(&owner)
            .is_some_and(|entry| entry.matches(self, &witness));
        if reused {
            crate::diagnostics::preparation_validation_reuse();
            #[cfg(debug_assertions)]
            assert!(
                self.preparation_still_available(preparation, None),
                "witnessed preparation availability diverged for {owner:?}: {witness:?}"
            );
            return true;
        }
        if !self.preparation_still_available(preparation, None) {
            return false;
        }
        self.store_preparation_validity(
            owner,
            Entry {
                witness,
                world: self.world.weak_identity(),
                content: std::sync::Arc::downgrade(&self.content),
            },
        );
        true
    }

    /// Exhaustive matching makes every new plan or reach kind choose explicitly.
    fn preparation_validity_scope(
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
        // The stamp proves the owner's record, so the work must be that record's.
        let recorded = self.preparation(owner)?;
        (ability.actor == owner
            && std::ptr::eq(recorded, preparation)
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
                stamp: self.actors.mutation_stamp(&id)?,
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
            .and_then(|actor| actor.combat.as_ref())
            .is_some_and(|combat| combat.creature().derived().contextual_health_recovery())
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
        self.lifecycle.preparation_passes = PreparationPasses(Some(Arc::new(pass)));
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
        let view = self.footprint_view();
        previous
            .unchanged
            .iter()
            .copied()
            .filter(|&owner| {
                self.waiting_preparation_target(owner)
                    .is_some_and(|target| {
                        // A changed owner, carrier or selection fails the
                        // footprint's own stamp, body region or selection check.
                        !changes.observers.contains(&target)
                            && view.excludes(owner, &changes.regions)
                    })
            })
            .collect()
    }

    /// The target of `owner`'s work, when that work stays waiting for as
    /// long as the inputs of its eligible check are unchanged. Its due time
    /// is part of the owner's record, so it stays not due at this tick.
    fn waiting_preparation_target(&self, owner: ActorId) -> Option<ActorId> {
        let preparation = self.preparation(owner)?;
        let target = self.preparation_validity_scope(owner, preparation)?.target;
        (!self.physics.displaced.contains(&owner)
            && !self.actor_frozen(target)
            && !self.contextual_health_recovery(owner)
            && !self.contextual_health_recovery(target))
        .then_some(target)
    }

    fn store_preparation_validity(&self, owner: ActorId, entry: Entry) {
        let mut rows = self
            .preparation_validity
            .0
            .lock()
            .expect("preparation validity");
        if rows.len() >= MAX_OWNERS && !rows.contains_key(&owner) {
            rows.pop_first();
        }
        rows.insert(owner, entry);
    }
}
