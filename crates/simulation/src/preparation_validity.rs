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
//! - the owner's [`SceneWitness`](crate::observation::SceneWitness) (eye scene:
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
use crate::abilities::Plan;
use crate::combat::Preparation;
use crate::mutation::MutationStamp;
use crate::observation::{ActorSceneWitness, SceneWitness};
use crate::{ActorId, Game, ItemId};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, Weak};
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
        let contextual = |id: ActorId| {
            self.actors
                .get(&id)
                .and_then(|actor| actor.combat.as_ref())
                .is_some_and(|combat| combat.creature().derived().contextual_health_recovery())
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
            recovery: (contextual(scope.owner) || contextual(scope.target)).then(|| {
                (
                    self.actors.perception_revision(),
                    self.combat.hostility.clone(),
                )
            }),
        })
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
