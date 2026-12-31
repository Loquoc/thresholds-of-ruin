//! Deterministic rules and actor-specific observations, without I/O or a clock.
//!
//! [`Game`] and [`ActionOutcome`] are backend-only types. Network adapters must
//! disclose observations and filter events; they must not serialize raw game state.
//!
//! # Reading paths
//!
//! - Construct validated [`rules::Ruleset`] and [`creatures::Content`] before
//!   building a game or creature. Deserialization alone is not content validation.
//! - Admit work with [`Game::admit_intention`], then let the scheduler select
//!   [`Game::execute_next_intention`]. Admission is not execution or payment.
//! - Use [`Game::observe`] for actor-specific disclosure. Raw plans, receipts and
//!   checkpoints are not client views, even when their types support serialization.
//! - Hosts using [`CandidateStep`] must settle private candidates before external
//!   publication. [`checkpoint`] describes capture and validated restoration.
//!
//! # A deterministic admitted action
//!
//! This minimal backend fixture has no creature catalog or network controller.
//! TOML parsing belongs to this caller, not to the simulation. Production hosts
//! additionally own authorization, region settlement, persistence and publication.
//!
//! ```
//! use std::num::NonZeroU64;
//! use tor_simulation::{Action, ActorId, Game, IntentionOrigin};
//! use tor_simulation::creatures::{Content, ScenarioCatalog};
//! use tor_simulation::rules::{Ruleset, DEFAULT_RULESET_TOML};
//! use tor_world::{Location, Position, RegionId};
//!
//! let document = toml::from_str(DEFAULT_RULESET_TOML).unwrap();
//! let rules = Ruleset::validate(document).unwrap();
//! let content = Content::new(rules, ScenarioCatalog::default()).unwrap();
//! let mut game = Game::two_room(42, content);
//! let actor = game.spawn_actor(
//!     Location { region: RegionId(1), position: Position { x: 1, y: 1, z: 0 } },
//!     NonZeroU64::new(100).unwrap(),
//! ).unwrap();
//!
//! let intention = game.admit_intention(actor, Action::Wait, IntentionOrigin::Human).unwrap();
//! assert_eq!(game.tick(), 0); // Admission does not advance time.
//! assert_eq!(game.pending_intention(actor).unwrap().id, intention);
//! let execution = game.execute_next_intention().unwrap();
//! assert_eq!(execution.intention.id, intention);
//! let outcome = execution.outcome.unwrap();
//! assert_eq!(outcome.actor, actor);
//! assert_eq!(outcome.at_tick, 0);
//! assert_eq!(outcome.next_tick, 100);
//! assert!(game.pending_intention(actor).is_none());
//! assert!(game.observe(actor).is_ok());
//!
//! let before = game.clone();
//! assert!(game.act(ActorId(u64::MAX), Action::Wait).is_err());
//! assert_eq!(game, before); // An invalid request changes no authoritative state.
//! ```

#[cfg(test)]
#[path = "../test_support/checkpoint_json.rs"]
mod checkpoint_fixture;
mod chunked_map;
mod draws;
pub mod identity;
pub use draws::DrawOwner;

mod item_identity;
pub use item_identity::{InvalidItemIdentity, ItemIdentity};
mod item_knowledge;
pub use item_knowledge::{BucStatus, ItemKnowledge, KnownEnchantments, KnownItemCondition};

pub mod abilities;
pub mod action_duration;
mod actions;
mod input_basis;
pub mod planes;
pub mod scripting;
pub use input_basis::InputBasis;
mod human_operands;
pub use human_operands::HumanOperandBinding;
mod actor_creatures;
mod actor_record;
mod actor_store;
mod affected_observers;
mod wizard_inspection;
pub use wizard_inspection::{WizardItemInstance, WizardTile};
mod mutation;
mod mutation_frame;
pub mod read_set;
mod write_set;
pub(crate) use mutation_frame::EntityMutationIdentity;
pub use write_set::{WorldState, WriteSet};
pub mod appearance_catalog;
pub mod appearance_state;
pub mod arena;
mod awareness;
pub mod chart;
pub mod chart_history;
pub mod content_ids;
pub mod control_scrolls;
mod creature_melee;
mod creature_time;
pub mod detection;
mod detection_lifecycle;
mod detection_magic;
pub mod equipment_capacity;
pub mod equipment_capture;
pub mod expertise;
mod hallucination;
mod hallucination_clock;
mod hazard_checks;
mod hearing;
mod lifecycle;
pub mod linked_hold;
mod linked_regions;
mod mapping_chart;
mod sound;
pub use mapping_chart::{MappingPlayerPosition, MappingPresentation};
mod mapping_history;
mod natural_rest;
mod preparation_facts;
mod preparation_validity;
pub mod projectile_profiles;
mod region_contributions;
mod residency;
mod scheduler_memo;
pub mod scope_projection;
mod scroll_perception;
mod search_clock;
pub mod spatial_scope;
mod transaction;
mod traps;
pub use traps::{trap_kind_valid, TrapRegionBoundary, TrapRegionPhase};
pub mod weapon_profiles;
pub use linked_hold::HoldId;
pub mod escape;
pub mod limits;
mod recovery_context;
pub mod rules;
pub mod run_policy;
mod sequence;
mod sequence_execution;
#[cfg(test)]
mod test_support;
pub mod unique_retrieval;
pub use actor_creatures::{CreatureIdentity, CreatureInspection};
pub mod ai;
mod ai_approach;
mod ai_effect_safety;
mod ai_item_use;
mod ai_items;
mod ai_ranged_items;
pub mod attacks;
pub mod attributes;
pub mod behavior;
mod boundary_effects;
mod bounded;
pub use boundary_effects::{BoundaryEffects, ObservationChange};
pub mod combat;
mod event_history;
pub use event_history::{CommitEventFacts, EventObservation, EventObservationWitness};
pub mod conditions;
pub mod cooldowns;
pub mod costs;
pub mod creatures;
pub mod damage;
pub mod dice;
pub mod discovery;
pub mod floor_activation;
pub use floor_activation::CandidateStep;
pub mod hd;
pub use hd::{HdCount, HdIndex};
pub mod health;
pub mod health_recovery;
mod intention;
pub mod nutrition;
pub mod player_advancement;
pub mod player_respec;
pub mod prepared_spawn;
pub mod supplies;
pub use intention::{
    IntentionControl, IntentionControlState, IntentionExecution, IntentionId, IntentionInput,
    IntentionOrigin, IntentionState, IntentionWork, MovementContext, QueuedIntention,
    TerminalExitContext,
};
pub mod locomotion;
pub mod perceived;
pub mod perception;
mod physics;
mod polymorph;
pub use physics::{BodySpec, Impact, MotionState, PhysicsEntity};
pub use polymorph::BodyTransitionResult;
mod armor;
mod item_store;
pub use armor::{ArmorMaterial, ArmorSpec};
mod equipment_generation;
mod item_transfer;
pub use item_transfer::{TransferBatch, TransferOperand, TransferTarget};
mod auto_pickup;
pub use auto_pickup::PickupLanding;
mod item_recipe;
mod items;
pub use item_recipe::{ItemInitialization, ItemOrigin, ItemRecipe};
mod projectile_recovery;
pub use equipment_generation::EquipmentGeneration;
mod equipment_magic;
pub use equipment_magic::{
    EquipmentAlteration, EquippedSelection, PlannedEquipmentAlteration, ResolvedEquipmentAlteration,
};
mod equipment_knowledge;
mod magic_items;
pub use items::{CurrencyKind, ItemClass, ItemSpec};
pub use magic_items::{
    ChargeRange, DeviceActivation, DeviceAim, DeviceSpec, IdentificationChoiceView, ItemDiscovery,
    ReadableSpec,
};
mod interactions;
pub use interactions::{
    Anatomy, AnatomySpec, ConsumableSpec, EdibleSpec, EquipmentSlot, EquipmentSlotId,
    EquipmentSlotView, EquipmentSpec, InteractionView, ItemCompletionView, ItemInteractionView,
    ItemRefusal, ItemRefusalView, PreparationView, Work,
};
pub mod checkpoint;
pub use checkpoint::PersistError;
pub mod diagnostics;
pub mod earned_growth;
mod explored_map;
mod fixture;
pub use explored_map::{
    map_work_counts, reset_map_work_counts, MapAppearance, MapAppearanceReuse, MapCellInput,
    MapDoorAppearance, MapItemAppearance, MapKnowledgeRoot, MapProjection, MapTrapAppearance,
    MapWindow, MapWorkCounts, ProjectedMapCell,
};
mod navigation_map;
mod observation;
mod periodic_relocation;
mod places;
mod portable_light;
pub mod progression;
pub mod public_plan;
pub mod quantity;
mod readied_ambush;
mod relocation;
pub use relocation::AuthoredTeleportLevels;
pub mod resolution_diagnostics;
pub mod resources;
pub mod survival_diagnostics;
pub mod theft;
pub use periodic_relocation::PeriodicRelocation;
pub use places::{NameOrigin, PlaceName};
pub use portable_light::{HeldLightSpec, LightRegionBoundary, PortableLightView};
mod streaming;
pub use streaming::{
    MemoryRecords, PinWork, RecordId, RecordStore, ReferencePoint, ReferencePointId,
    ReferenceTarget, RegionIdentities, RegionRecord, RegionRecordData, RegionRoot, RegionState,
    RegionTransition, TransitionError, TransitionReport, UnbuiltRegion,
};
mod travel;
pub use travel::TravelStep;

pub use observation::{
    ActorView, CellView, CorpseAppearance, ExitView, GroundItemView, ItemView, KnownPlace,
    MapObservation, Observation, SupplyView, TrapView, WornView,
};

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;

use tor_world::{Derived, Direction, Location, Passage, Position, Region, RegionId, Shared, World};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct ActorId(pub u64);

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct ItemId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Action {
    Escape {
        hold: linked_hold::HoldId,
    },
    ChooseGrowthSource {
        basis: player_advancement::AdvancementBasis,
        source: earned_growth::GrowthSource,
    },
    Respec {
        basis: player_advancement::AdvancementBasis,
        replacement: player_respec::ReplacementOperation,
        supplies: supplies::SupplySelection,
    },
    ChooseIntellectExpertise {
        basis: player_advancement::AdvancementBasis,
        choice: player_advancement::IntellectExpertiseOperation,
    },
    Purchase {
        basis: player_advancement::AdvancementBasis,
        purchase: player_advancement::PurchaseOperation,
    },
    Equip {
        item: ItemId,
        slot: EquipmentSlotId,
    },
    Unequip {
        item: ItemId,
    },
    Ignite {
        item: ItemId,
    },
    Extinguish {
        item: ItemId,
    },
    Drink {
        item: ItemId,
    },
    Read {
        item: ItemId,
    },
    Zap {
        item: ItemId,
        aim: DeviceAim,
    },
    Identify {
        choice: IntentionId,
        #[serde(deserialize_with = "crate::bounded::required_option")]
        item: Option<ItemId>,
    },
    Eat {
        item: ItemId,
    },
    UseAbility {
        id: content_ids::AbilityId,
        invocation: crate::abilities::AbilityInvocation,
        supplies: supplies::SupplySelection,
    },
    ExamineTrap {
        trap: u64,
    },
    SetDoor {
        door: u64,
        open: bool,
    },
    Move(Direction),
    TouchApparentObject {
        subject: ActorId,
        quantity: Option<u64>,
    },
    Take {
        item: ItemId,
        quantity: Option<u64>,
    },
    Drop {
        item: ItemId,
        quantity: Option<u64>,
    },
    TransferBatch(TransferBatch),
    Wait,
    /// Return to the home plane, when the actor's stay offers it.
    ReturnPlane,
}
impl<'de> serde::Deserialize<'de> for Action {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Adjacent-tag derives also accept a positional outer tuple. Admission
        // operands require their exact named object at every public boundary.
        #[derive(serde::Deserialize)]
        #[serde(
            tag = "type",
            content = "value",
            rename_all = "snake_case",
            deny_unknown_fields
        )]
        enum Fields {
            #[serde(deserialize_with = "crate::escape::read_action")]
            Escape {
                hold: linked_hold::HoldId,
            },
            ChooseGrowthSource {
                basis: player_advancement::AdvancementBasis,
                source: earned_growth::GrowthSource,
            },
            Respec {
                basis: player_advancement::AdvancementBasis,
                replacement: player_respec::ReplacementOperation,
                supplies: supplies::SupplySelection,
            },
            ChooseIntellectExpertise {
                basis: player_advancement::AdvancementBasis,
                choice: player_advancement::IntellectExpertiseOperation,
            },
            Purchase {
                basis: player_advancement::AdvancementBasis,
                purchase: player_advancement::PurchaseOperation,
            },
            Equip {
                item: ItemId,
                slot: EquipmentSlotId,
            },
            Unequip {
                item: ItemId,
            },
            Ignite {
                item: ItemId,
            },
            Extinguish {
                item: ItemId,
            },
            Drink {
                item: ItemId,
            },
            Read {
                item: ItemId,
            },
            Zap {
                item: ItemId,
                aim: DeviceAim,
            },
            Identify {
                choice: IntentionId,
                #[serde(deserialize_with = "crate::bounded::required_option")]
                item: Option<ItemId>,
            },
            Eat {
                item: ItemId,
            },
            UseAbility {
                id: content_ids::AbilityId,
                invocation: crate::abilities::AbilityInvocation,
                supplies: supplies::SupplySelection,
            },
            ExamineTrap {
                trap: u64,
            },
            SetDoor {
                door: u64,
                open: bool,
            },
            Move(Direction),
            TouchApparentObject {
                subject: ActorId,
                #[serde(deserialize_with = "crate::bounded::required_option")]
                quantity: Option<u64>,
            },
            Take {
                item: ItemId,
                quantity: Option<u64>,
            },
            Drop {
                item: ItemId,
                quantity: Option<u64>,
            },
            TransferBatch(TransferBatch),
            Wait,
            ReturnPlane,
        }
        Ok(match bounded::named_map(deserializer)? {
            Fields::Escape { hold } => Self::Escape { hold },
            Fields::ChooseGrowthSource { basis, source } => {
                Self::ChooseGrowthSource { basis, source }
            }
            Fields::Respec {
                basis,
                replacement,
                supplies,
            } => Self::Respec {
                basis,
                replacement,
                supplies,
            },
            Fields::ChooseIntellectExpertise { basis, choice } => {
                Self::ChooseIntellectExpertise { basis, choice }
            }
            Fields::Purchase { basis, purchase } => Self::Purchase { basis, purchase },
            Fields::Equip { item, slot } => Self::Equip { item, slot },
            Fields::Unequip { item } => Self::Unequip { item },
            Fields::Ignite { item } => Self::Ignite { item },
            Fields::Extinguish { item } => Self::Extinguish { item },
            Fields::Drink { item } => Self::Drink { item },
            Fields::Read { item } => Self::Read { item },
            Fields::Zap { item, aim } => Self::Zap { item, aim },
            Fields::Identify { choice, item } => Self::Identify { choice, item },
            Fields::Eat { item } => Self::Eat { item },
            Fields::UseAbility {
                id,
                invocation,
                supplies,
            } => Self::UseAbility {
                id,
                invocation,
                supplies,
            },
            Fields::ExamineTrap { trap } => Self::ExamineTrap { trap },
            Fields::SetDoor { door, open } => Self::SetDoor { door, open },
            Fields::Move(direction) => Self::Move(direction),
            Fields::TouchApparentObject { subject, quantity } => {
                Self::TouchApparentObject { subject, quantity }
            }
            Fields::Take { item, quantity } => Self::Take { item, quantity },
            Fields::Drop { item, quantity } => Self::Drop { item, quantity },
            Fields::TransferBatch(batch) => Self::TransferBatch(batch),
            Fields::Wait => Self::Wait,
            Fields::ReturnPlane => Self::ReturnPlane,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleError {
    TimeExhausted,
    QueueFull,
    InvalidIntention,
}

/// An unmet structural requirement safe to explain to the action's owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionRequirement {
    WieldLauncher,
    CompatibleAmmunition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameError {
    PopulationCapacity(prepared_spawn::PopulationCapacity),
    Build(creatures::BuildError),
    Creature(creatures::CreatureStateError),
    /// Automatic growth failed at candidate finalization, not action admission.
    /// Hosts must preserve the refused execution rather than retire its intention.
    Growth(creatures::CreatureStateError),
    Schedule(ScheduleError),
    Run(crate::run_policy::RunError),
    Rule(abilities::RuleError),
    UnknownActor,
    NotActorsTurn,
    InvalidLocation,
    Occupied,
    Blocked,
    StepNeedsSupport,
    HeldUpByCreature,
    /// Transient admission refusal for a disclosed door on the attempted Travel step.
    TravelBlockedByClosedDoor,
    /// A plane shift has no counterpart, or the body would not fit there.
    PlaneShiftBlocked,
    /// The actor is not away from home, or its stay offers no return action.
    NoPlaneReturn,
    StairsWhileLevitating,
    /// No distinction between unknown, hidden, carried, and out-of-reach items.
    ItemUnavailable,
    ActionRequirement(ActionRequirement),
    InsufficientGrip,
    InvalidQuantity,
    /// A valid transfer amount would overflow the compatible destination stack.
    StackQuantityOverflow,
    DoorUnavailable,
    /// The addressed door is reachable and perceived in the requested state.
    DisclosedDoorAlreadyInState,
    IdentityExhausted,
    ActorBusy,
    /// The scenario disables owner advancement choices.
    AdvancementLocked,
    /// Script setup was invalid or repeated.
    Script,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutcomeKind {
    TrapExamined {
        trap: u64,
    },
    /// The actor returned to its home plane.
    PlaneReturned {
        from: Location,
        to: Location,
    },
    IdentificationResolved {
        choice: IntentionId,
        item: Option<ItemId>,
    },
    ApparentObjectTouched {
        subject: ActorId,
    },
    EscapeStarted {
        hold: linked_hold::HoldId,
    },
    GrowthSourceChosen {
        basis: player_advancement::AdvancementBasis,
        source: earned_growth::GrowthSource,
    },
    RespecStarted {
        basis: player_advancement::AdvancementBasis,
        replacement: player_respec::ReplacementOperation,
    },
    IntellectExpertiseChosen {
        basis: player_advancement::AdvancementBasis,
        choice: player_advancement::IntellectExpertiseOperation,
    },
    Purchased {
        basis: player_advancement::AdvancementBasis,
        purchase: player_advancement::PurchaseOperation,
    },
    AbilityStarted {
        reference: perception::ActorReferenceKind,
        id: content_ids::AbilityId,
        name: String,
        target: ActorId,
    },
    ItemStarted {
        work: Work,
    },
    DoorChanged {
        door: u64,
        open: bool,
    },
    Moved {
        from: Location,
        to: Location,
    },
    Crumbled {
        item: ItemId,
        quantity: u64,
    },
    Taken {
        item: ItemId,
        result: ItemId,
        quantity: u64,
    },
    Dropped {
        item: ItemId,
        result: ItemId,
        quantity: u64,
    },
    /// The actor took the scenario's exit; scripts decide what it means.
    Escaped,
    Waited,
}

/// An authoritative outcome, not a client message.
///
/// `at_tick` is the action's execution boundary. Immediate actions apply their
/// effects there, then recover; timed abilities and item work start or resume
/// preparation and apply their effects only when that work completes.
/// `next_tick` is the next scheduled actor's decision time, which may equal
/// `at_tick` when several actors are ready together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionOutcome {
    pub actor: ActorId,
    pub at_tick: u64,
    pub kind: OutcomeKind,
    /// Successful follow-up rows from the same action, in request order.
    pub additional_transfers: Vec<OutcomeKind>,
    pub next_actor: Option<ActorId>,
    pub next_tick: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Actor {
    birth_gender: Option<creatures::Gender>,
    form_gender: Option<creatures::Gender>,
    natural_rest: Option<natural_rest::LairRest>,
    hallucination: Option<hallucination_clock::HallucinationCadence>,
    guise: perception::GuiseState,
    readied_ambush: readied_ambush::ReadiedAmbush,
    holds: linked_hold::HoldBook,
    behavior: behavior::Behavior,
    awareness: awareness::Awareness,
    control: control_scrolls::ControlState,
    active_since: u64,
    anatomy: interactions::Anatomy,
    equipment: BTreeMap<EquipmentSlotId, ItemId>,
    pending: Option<combat::Preparation>,
    combat: Option<combat::CombatState>,
    body: Shared<BodySpec>,
    motion: MotionState,
    location: Location,
    orientation: u8,
    turn_ticks: NonZeroU64,
    ready_at: u64,
    visited: BTreeSet<RegionId>,
    knowledge: Shared<BTreeSet<crate::ItemIdentity>>,
    known_charges: Shared<crate::magic_items::ChargeKnowledge>,
    known_equipment: Shared<crate::equipment_knowledge::EquipmentKnowledge>,
    discovery: Shared<discovery::DiscoveryKnowledge>,
    search_clock: search_clock::SearchClock,
    periodic_relocations: periodic_relocation::RelocationBook,
    trap_contacts: Shared<traps::TrapContacts>,
    spatial_condition_anchors: traps::SpatialConditionAnchors,
    identification: Option<magic_items::IdentificationChoice>,
    recognized_abilities: Shared<BTreeSet<content_ids::AbilityId>>,
    public_plan: Option<Shared<public_plan::PublicPlanObservation>>,
    /// The asset clients draw it with.
    asset: Option<String>,
    /// Unset while this record's latest publication may have changed more
    /// than awareness. After awareness-only edits, the stamp of the
    /// publication whose content the record still holds in every other
    /// field. Derived: never saved or compared.
    substance: tor_world::Derived<Option<crate::mutation::MutationStamp>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum ItemLocation {
    Ground(Location),
    Carried(ActorId),
}

/// Authoritative remains. The private death clock is never part of
/// the appearance sent to an observer or of an immutable item definition.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
struct CorpseState {
    actor: ActorId,
    death_tick: u64,
    asset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gender: Option<creatures::Gender>,
}

impl CorpseState {
    fn appearance(&self) -> CorpseAppearance {
        CorpseAppearance {
            actor: self.actor,
            asset: self.asset.clone(),
            gender: self.gender,
        }
    }
}

impl<'de> serde::Deserialize<'de> for CorpseState {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            actor: ActorId,
            death_tick: u64,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            asset: Option<String>,
            gender: Option<creatures::Gender>,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            actor: fields.actor,
            death_tick: fields.death_tick,
            asset: fields.asset,
            gender: fields.gender,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Item {
    #[serde(skip_serializing_if = "Option::is_none")]
    ward: Option<items::GroundWard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    projectile_claims: projectile_recovery::Claims,
    /// Captured at death; authored item properties cannot create this provenance.
    corpse: Option<CorpseState>,
    condition: armor::ItemCondition,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    charges: Option<u16>,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    relocation_elapsed: Option<u64>,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    fuel: Option<portable_light::FuelState>,
    motion: MotionState,
    orientation: u8,
    origin: ItemOrigin,
    spec: Shared<ItemSpec>,
    quantity: u64,
    #[serde(deserialize_with = "supplies::read_holds")]
    holds: Vec<supplies::ItemHold>,
    location: ItemLocation,
}
impl<'de> serde::Deserialize<'de> for Item {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            ward: Option<items::GroundWard>,
            projectile_claims: projectile_recovery::Claims,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            corpse: Option<CorpseState>,
            condition: armor::ItemCondition,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            charges: Option<u16>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            relocation_elapsed: Option<u64>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            fuel: Option<portable_light::FuelState>,
            motion: MotionState,
            orientation: u8,
            origin: ItemOrigin,
            spec: Shared<ItemSpec>,
            quantity: u64,
            #[serde(deserialize_with = "supplies::read_holds")]
            holds: Vec<supplies::ItemHold>,
            location: ItemLocation,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        Ok(Self {
            ward: fields.ward,
            projectile_claims: fields.projectile_claims,
            corpse: fields.corpse,
            condition: fields.condition,
            charges: fields.charges,
            relocation_elapsed: fields.relocation_elapsed,
            fuel: fields.fuel,
            motion: fields.motion,
            orientation: fields.orientation,
            origin: fields.origin,
            spec: fields.spec,
            quantity: fields.quantity,
            holds: fields.holds,
            location: fields.location,
        })
    }
}

/// In-memory authoritative state. Persistence and controller ownership live in
/// the server layer. Scenario roles are explicit persisted identity data and do
/// not follow transient controller ownership.
#[derive(Debug, PartialEq, Eq)]
pub struct Game {
    content: std::sync::Arc<creatures::Content>,
    combat: combat::CombatWorld,
    /// Rules randomness, one stream per owner. See [`draws`].
    draws: draws::Draws,
    event_log: Vec<combat::CombatEvent>,
    event_receipts: event_history::EventReceipts,
    event_origins: event_history::EventOrigins,
    /// Optional backend observations; deliberately excluded from checkpoints.
    combat_diagnostics: Option<Shared<resolution_diagnostics::CombatDiagnostics>>,
    survival_diagnostics: Option<Shared<survival_diagnostics::SurvivalBatch>>,
    physics: physics::Physics,
    /// Per-actor tables are shared as a whole as well as per entry: every
    /// command copies the game more than once, and copying or dropping a map
    /// of every actor's entry would cost work in proportion to the population.
    navigation: Shared<BTreeMap<ActorId, Shared<travel::Navigation>>>,
    explored_maps: Shared<BTreeMap<ActorId, Shared<explored_map::ExploredMap>>>,
    chart_history: Shared<BTreeMap<ActorId, chart_history::Owner>>,
    map_validation: Derived<explored_map::MapValidationCache>,
    map_scenes: Derived<explored_map::MapSceneMemo>,
    spatial_registry: Shared<spatial_scope::registry::Registry>,
    world: Shared<World>,
    seed: u64,
    tick: u64,
    /// Actor-local clocks and the derived absolute deadline index avoid global timer walks.
    actors: actor_store::ActorStore,
    items: item_store::ItemStore,
    /// Identity counters, one namespace per creating region; see [`identity`].
    actor_ids: identity::IdentitySpace,
    item_ids: identity::IdentitySpace,
    door_ids: identity::IdentitySpace,
    hold_ids: identity::IdentitySpace,
    intentions: Shared<intention::IntentionQueue>,
    /// Region streaming state; empty unless regions were frozen or detached.
    lifecycle: streaming::Lifecycle,
    scenario_policy: floor_activation::ScenarioPolicy,
    authored_teleport_levels: AuthoredTeleportLevels,
    floor_activation: Option<floor_activation::ActivationState>,
    unique_retrieval: Option<unique_retrieval::UniqueRetrievalState>,
    /// Internal continuation boundary, drained before engine admission. Not a
    /// client event or a serialized event queue.
    population_entry_boundary: Option<u64>,
    preparation_region_boundary: Option<theft::PreparationRegionBoundary>,
    /// Candidate-owned preparation dependency facts.
    preparation_facts: Derived<preparation_facts::PreparationFacts>,
    /// Witnessed ordered-availability results.
    preparation_validity: Derived<preparation_validity::PreparationValidity>,
    /// Where the running transaction started; see [`transaction`].
    transaction: Derived<transaction::TransactionStart>,
    /// Where residency was last settled; see [`Game::mark_residency_settled`].
    residency_mark: Derived<transaction::TransactionStart>,
    trap_region_boundary: Option<traps::TrapRegionBoundary>,
    light_region_boundary: Option<portable_light::LightRegionBoundary>,
    light_settled: Option<portable_light::LightSettled>,
    trap_resolution: Option<traps::TrapResolution>,
    body_return_finalization: polymorph::BodyReturnFinalization,
    host_region_continuation: bool,
    /// Transient compatibility mode while verifying a recorded intention failure.
    replaying_intention_failure: bool,
    /// Whose turn is being retried after a refusal, while other actors' work
    /// that cannot finish is interrupted. Transient, like the mode above.
    abandoning_work_during: Option<ActorId>,
    /// Plane rules and stays; `None` for games that declare no planes.
    planes: Option<planes::PlaneState>,
    /// Persisted scenario script values; `None` for unscripted games.
    script: Option<scripting::ScriptState>,
    /// Derived bit per bound hook kind; zero makes every fact site one branch.
    hook_mask: u64,
    /// The installed runtime. Not state: ignored by equality and checkpoints.
    hook_port: scripting::HookPort,
    /// Boundary outputs for the host; drained after each transaction.
    script_report: scripting::ReportSlot,
}
impl Clone for Game {
    fn clone(&self) -> Self {
        crate::diagnostics::game_clone();
        Self {
            content: self.content.clone(),
            combat: self.combat.clone(),
            draws: self.draws.clone(),
            event_log: self.event_log.clone(),
            event_receipts: self.event_receipts.clone(),
            event_origins: self.event_origins.clone(),
            combat_diagnostics: self.combat_diagnostics.clone(),
            survival_diagnostics: self.survival_diagnostics.clone(),
            physics: self.physics.clone(),
            navigation: self.navigation.clone(),
            explored_maps: self.explored_maps.clone(),
            chart_history: self.chart_history.clone(),
            map_validation: self.map_validation.clone(),
            map_scenes: self.map_scenes.clone(),
            spatial_registry: self.spatial_registry.clone(),
            world: self.world.clone(),
            seed: self.seed,
            tick: self.tick,
            actors: self.actors.clone(),
            items: self.items.clone(),
            actor_ids: self.actor_ids.clone(),
            item_ids: self.item_ids.clone(),
            door_ids: self.door_ids.clone(),
            hold_ids: self.hold_ids.clone(),
            intentions: self.intentions.clone(),
            lifecycle: self.lifecycle.clone(),
            scenario_policy: self.scenario_policy.clone(),
            authored_teleport_levels: self.authored_teleport_levels.clone(),
            floor_activation: self.floor_activation.clone(),
            unique_retrieval: self.unique_retrieval.clone(),
            population_entry_boundary: self.population_entry_boundary,
            preparation_region_boundary: self.preparation_region_boundary.clone(),
            preparation_facts: self.preparation_facts.clone(),
            preparation_validity: self.preparation_validity.clone(),
            transaction: self.transaction.clone(),
            residency_mark: self.residency_mark.clone(),
            trap_region_boundary: self.trap_region_boundary.clone(),
            light_region_boundary: self.light_region_boundary.clone(),
            light_settled: self.light_settled.clone(),
            trap_resolution: self.trap_resolution.clone(),
            body_return_finalization: self.body_return_finalization.clone(),
            host_region_continuation: self.host_region_continuation,
            replaying_intention_failure: self.replaying_intention_failure,
            abandoning_work_during: self.abandoning_work_during,
            planes: self.planes.clone(),
            script: self.script.clone(),
            hook_mask: self.hook_mask,
            hook_port: self.hook_port.clone(),
            script_report: self.script_report.clone(),
        }
    }
}

/// Exact ceil(sqrt(2) * base), with checked integer arithmetic.
fn movement_cost(base: u64, direction: Direction) -> Result<u64, GameError> {
    if direction.components().is_none() {
        return Ok(base);
    }
    let squared = u128::from(base)
        .pow(2)
        .checked_mul(2)
        .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
    let root = squared.isqrt();
    u64::try_from(root + u128::from(root * root != squared))
        .map_err(|_| GameError::Schedule(crate::ScheduleError::TimeExhausted))
}

impl Game {
    /// Package construction helpers keep authored identities stable across edits.
    pub fn authored_cell_valid(&self, at: Location) -> bool {
        self.world.contains(at) && !self.world.is_wall(at)
    }
    pub fn authored_links_clear(&self) -> bool {
        self.world.authored_links_clear()
    }
    /// Keep every allocation namespace beyond a retained future when restoring
    /// an older game. Existing entities keep their identity; newly created
    /// entities and work must not reuse identities from the abandoned branch.
    pub fn continue_identities(&mut self, later: &Game) {
        self.actor_ids.continue_from(&later.actor_ids);
        self.item_ids.continue_from(&later.item_ids);
        self.door_ids.continue_from(&later.door_ids);
        self.hold_ids.continue_from(&later.hold_ids);
        self.continue_record_ids(later);
        self.continue_intention_ids(later);
    }

    /// The region whose namespace a new item at `location` is issued from:
    /// its cell's, or its carrier's.
    pub(crate) fn item_creation_region(
        &self,
        location: ItemLocation,
    ) -> Result<RegionId, GameError> {
        match location {
            ItemLocation::Ground(at) => Ok(at.region),
            ItemLocation::Carried(actor) => self
                .known_actor_region(actor)
                .ok_or(GameError::UnknownActor),
        }
    }
    /// The identity the next item created at `location` receives.
    pub(crate) fn next_item_at(&self, location: ItemLocation) -> Result<ItemId, GameError> {
        let region = self.item_creation_region(location)?;
        self.item_ids.next(region).map(ItemId)
    }

    /// Leave only `remaining` item identities in every loaded region, for
    /// capacity tests.
    pub fn leave_item_identities(&mut self, remaining: u64) {
        let regions: Vec<_> = self.world.loaded_regions().collect();
        for region in regions {
            self.item_ids.leave(region, remaining);
        }
    }
    /// Leave only `remaining` actor identities in every loaded region.
    pub fn leave_actor_identities(&mut self, remaining: u64) {
        let regions: Vec<_> = self.world.loaded_regions().collect();
        for region in regions {
            self.actor_ids.leave(region, remaining);
        }
    }
    /// The next identity of each kind in the setup namespace: the small
    /// numbers scenario setup and host placement allocate.
    #[cfg(test)]
    pub(crate) fn next_setup_item_id(&self) -> u64 {
        self.item_ids.next(identity::SETUP).unwrap_or(u64::MAX)
    }
    #[cfg(test)]
    pub(crate) fn next_setup_actor_id(&self) -> u64 {
        self.actor_ids.next(identity::SETUP).unwrap_or(u64::MAX)
    }
    #[cfg(test)]
    pub(crate) fn next_setup_door_id(&self) -> u64 {
        self.door_ids.next(identity::SETUP).unwrap_or(u64::MAX)
    }
    /// The next identity of each kind created during play in `region`.
    #[cfg(test)]
    pub(crate) fn next_runtime_item_id(&self, region: u64) -> u64 {
        self.item_ids.next(RegionId(region)).unwrap_or(u64::MAX)
    }
    #[cfg(test)]
    pub(crate) fn next_runtime_actor_id(&self, region: u64) -> u64 {
        self.actor_ids.next(RegionId(region)).unwrap_or(u64::MAX)
    }
    /// Exhaust item identities in every loaded region, for exhaustion tests.
    #[cfg(test)]
    pub(crate) fn exhaust_item_identities(&mut self) {
        self.leave_item_identities(0);
    }
    /// Whether `id` was ever issued to an actor, alive, dead or removed.
    pub fn actor_issued(&self, id: ActorId) -> bool {
        self.actor_ids.issued(id.0)
    }
    /// Whether `id` was ever issued to an item.
    pub fn item_issued(&self, id: ItemId) -> bool {
        self.item_ids.issued(id.0)
    }
    /// Whether `id` was ever issued to a door.
    pub fn door_issued(&self, id: u64) -> bool {
        self.door_ids.issued(id)
    }
    /// Whether `id` was ever issued to a hold.
    pub fn hold_issued(&self, id: linked_hold::HoldId) -> bool {
        self.hold_ids.issued(id.0)
    }

    pub fn spawn_authored_actor(
        &mut self,
        id: u64,
        at: Location,
        ticks: NonZeroU64,
    ) -> Result<ActorId, GameError> {
        if !identity::IdentitySpace::representable(id) || self.actors.contains_key(&ActorId(id)) {
            return Err(GameError::IdentityExhausted);
        }
        self.insert_actor(ActorId(id), at, ticks)
    }
    pub fn place_authored_item(
        &mut self,
        id: u64,
        at: Location,
        identity: ItemIdentity,
        name: String,
        owner: Option<ActorId>,
    ) -> Result<ItemId, GameError> {
        if !identity::IdentitySpace::representable(id) || self.items.contains_key(&ItemId(id)) {
            return Err(GameError::IdentityExhausted);
        }
        if owner.is_some_and(|a| !self.actors.contains_key(&a)) {
            return Err(GameError::UnknownActor);
        }
        let result = self.insert_item(ItemId(id), at, identity, name);
        if let (Ok(item), Some(actor)) = (&result, owner) {
            self.items
                .edit(*item, |item| item.location = ItemLocation::Carried(actor))
                .expect("placed item");
        }
        result
    }
    pub fn place_authored_door(
        &mut self,
        id: u64,
        at: Location,
        open: bool,
        height: u8,
    ) -> Result<u64, GameError> {
        if !identity::IdentitySpace::representable(id) || self.world.door_location(id).is_some() {
            return Err(GameError::IdentityExhausted);
        }
        self.insert_door(id, at, open, height)
    }
    /// Add immutable concealment to an already placed physical door.
    pub fn conceal_door(
        &mut self,
        at: Location,
        concealment: tor_world::Concealment,
    ) -> Result<(), GameError> {
        self.world
            .conceal_door(at, concealment)
            .map_err(|_| GameError::InvalidLocation)
    }
    /// Place authored physical ground-contact metadata; this is not an activation.
    pub fn place_trap(&mut self, at: Location, trap: tor_world::Trap) -> Result<(), GameError> {
        if !traps::trap_content_valid(&self.content, &trap.kind)
            || self.knows_concealed_feature(tor_world::ConcealedFeatureId::Trap(trap.id))
        {
            return Err(GameError::InvalidLocation);
        }
        self.world
            .place_trap(at, trap)
            .map_err(|_| GameError::InvalidLocation)
    }
    fn reach(&self, from: Location, direction: Direction) -> Option<(Location, u8)> {
        if direction.components().is_some() {
            self.world
                .diagonal_reach(from, direction, |side| side == from || !self.occupied(side))
        } else {
            self.world
                .adjacent(from, direction)
                .map(|to| (to, self.world.crossing_rotation(from, direction)))
        }
    }

    pub fn content(&self) -> &std::sync::Arc<creatures::Content> {
        &self.content
    }

    pub fn new(world: World, seed: u64, content: std::sync::Arc<creatures::Content>) -> Self {
        Self {
            content,
            combat: combat::CombatWorld::new(),
            draws: draws::Draws::new(seed),
            event_log: Vec::new(),
            event_receipts: Default::default(),
            event_origins: Default::default(),
            combat_diagnostics: None,
            survival_diagnostics: None,
            physics: physics::Physics::default(),
            navigation: Shared::default(),
            explored_maps: Shared::default(),
            chart_history: Shared::new(BTreeMap::new()),
            map_validation: Default::default(),
            map_scenes: Default::default(),
            spatial_registry: Shared::new(Default::default()),
            world: Shared::new(world),
            seed,
            tick: 0,
            actors: actor_store::ActorStore::default(),
            items: item_store::ItemStore::default(),
            actor_ids: Default::default(),
            item_ids: Default::default(),
            door_ids: Default::default(),
            hold_ids: Default::default(),
            intentions: Shared::default(),
            lifecycle: streaming::Lifecycle::default(),
            scenario_policy: floor_activation::ScenarioPolicy::default(),
            authored_teleport_levels: AuthoredTeleportLevels::default(),
            floor_activation: None,
            unique_retrieval: None,
            population_entry_boundary: None,
            preparation_region_boundary: None,
            preparation_facts: Default::default(),
            preparation_validity: Default::default(),
            transaction: Default::default(),
            residency_mark: Default::default(),
            trap_region_boundary: None,
            light_region_boundary: None,
            light_settled: None,
            trap_resolution: None,
            body_return_finalization: Default::default(),
            host_region_continuation: false,
            replaying_intention_failure: false,
            abandoning_work_during: None,
            planes: None,
            script: None,
            hook_mask: 0,
            hook_port: Default::default(),
            script_report: Default::default(),
        }
    }

    /// Scenario setup operation; a network client cannot spawn an actor directly.
    /// Movement/wait use `turn_ticks`; taking an item uses half, rounded upward.
    pub fn spawn_actor(
        &mut self,
        location: Location,
        turn_ticks: NonZeroU64,
    ) -> Result<ActorId, GameError> {
        if !self.world.walkable(location) {
            return Err(GameError::InvalidLocation);
        }
        if self.occupied(location) {
            return Err(GameError::Occupied);
        }
        let id = ActorId(self.actor_ids.next(identity::SETUP)?);
        self.insert_actor(id, location, turn_ticks)
    }

    /// Spawn an actor during play, with an identity from the namespace of
    /// the region it appears in. [`Game::spawn_actor`] is for scenario setup.
    pub fn spawn_actor_in_region(
        &mut self,
        location: Location,
        turn_ticks: NonZeroU64,
    ) -> Result<ActorId, GameError> {
        let id = self.birth_identity(location)?;
        self.insert_actor(id, location, turn_ticks)
    }

    /// The identity an actor born at `location` receives, once the location
    /// is checked: a bad location is reported as such, not as exhaustion.
    pub(crate) fn birth_identity(&self, location: Location) -> Result<ActorId, GameError> {
        if !self.world.walkable(location) {
            return Err(GameError::InvalidLocation);
        }
        if self.occupied(location) {
            return Err(GameError::Occupied);
        }
        self.actor_ids.next(location.region).map(ActorId)
    }

    /// Spawn an actor with identity `id`, which is then issued.
    fn insert_actor(
        &mut self,
        id: ActorId,
        location: Location,
        turn_ticks: NonZeroU64,
    ) -> Result<ActorId, GameError> {
        if !self.world.walkable(location) {
            return Err(GameError::InvalidLocation);
        }
        if self.occupied(location) {
            return Err(GameError::Occupied);
        }
        self.actor_ids.reserve(id.0)?;
        self.actors.insert(
            id,
            Actor {
                birth_gender: None,
                form_gender: None,
                natural_rest: None,
                hallucination: None,
                guise: perception::GuiseState::default(),
                readied_ambush: readied_ambush::ReadiedAmbush::default(),
                holds: linked_hold::HoldBook::default(),
                behavior: behavior::Behavior::at_home(self.seed, id, location),
                active_since: self.tick,
                anatomy: interactions::Anatomy::default(),
                equipment: BTreeMap::new(),
                combat: None,
                pending: None,
                body: Shared::default(),
                motion: MotionState::default(),
                location,
                orientation: 0,
                turn_ticks,
                ready_at: self.tick,
                visited: BTreeSet::from([location.region]),
                knowledge: Shared::default(),
                known_charges: Shared::default(),
                known_equipment: Shared::default(),
                discovery: Shared::default(),
                awareness: Default::default(),
                control: Default::default(),
                search_clock: Default::default(),
                periodic_relocations: Default::default(),
                trap_contacts: Shared::default(),
                spatial_condition_anchors: Default::default(),
                identification: None,
                recognized_abilities: Shared::default(),
                public_plan: None,
                asset: None,
                substance: Default::default(),
            },
        );
        self.sync_actor_lifecycle(id)?;
        Ok(id)
    }

    /// Scenario setup operation, distinct from player inventory manipulation.
    pub fn place_item(
        &mut self,
        location: Location,
        identity: ItemIdentity,
        name: String,
    ) -> Result<ItemId, GameError> {
        if !self.world.walkable(location) {
            return Err(GameError::InvalidLocation);
        }
        let id = ItemId(self.item_ids.next(identity::SETUP)?);
        self.insert_item(id, location, identity, name)
    }

    /// Place an ordinary item during play, with an identity from the
    /// namespace of the region it appears in. [`Game::place_item`] is for
    /// scenario setup.
    pub fn place_item_in_region(
        &mut self,
        location: Location,
        identity: ItemIdentity,
        name: String,
    ) -> Result<ItemId, GameError> {
        if !self.world.walkable(location) {
            return Err(GameError::InvalidLocation);
        }
        let id = ItemId(self.item_ids.next(location.region)?);
        self.insert_item(id, location, identity, name)
    }

    /// Place an ordinary item with identity `id`, which is then issued.
    fn insert_item(
        &mut self,
        id: ItemId,
        location: Location,
        identity: ItemIdentity,
        name: String,
    ) -> Result<ItemId, GameError> {
        if !self.world.walkable(location) {
            return Err(GameError::InvalidLocation);
        }
        self.item_ids.reserve(id.0)?;
        self.items.insert(
            id,
            Item {
                condition: crate::armor::ItemCondition::default(),
                charges: None,
                ward: None,
                projectile_claims: None,
                relocation_elapsed: None,
                fuel: None,
                corpse: None,
                holds: vec![],
                motion: MotionState::default(),
                orientation: 0,
                origin: ItemOrigin::Direct,
                spec: Shared::new(ItemSpec::ordinary(identity, name)),
                quantity: 1,
                location: ItemLocation::Ground(location),
            },
        );
        Ok(id)
    }

    /// How tall a door based at `at` could be.
    pub fn door_clearance(&self, at: Location) -> u8 {
        self.world.door_clearance(at)
    }

    /// Whether a door this tall at `at` would leave its doorway open above it.
    pub fn doorway_open_above(&self, at: Location, height: u8) -> bool {
        self.world.doorway_open_above(at, height)
    }

    /// Author a door `height` cells tall; a closed door cannot cover an actor
    /// or ground object in any of its cells.
    pub fn place_door(
        &mut self,
        location: Location,
        open: bool,
        height: u8,
    ) -> Result<u64, GameError> {
        let id = self.door_ids.next(identity::SETUP)?;
        self.insert_door(id, location, open, height)
    }

    /// Author a door with identity `id`, which is then issued.
    fn insert_door(
        &mut self,
        id: u64,
        location: Location,
        open: bool,
        height: u8,
    ) -> Result<u64, GameError> {
        if !open && self.door_obstructed(location, height) {
            return Err(GameError::InvalidLocation);
        }
        let affected = self.hold_geometry_candidates((0..i32::from(height)).filter_map(|offset| {
            location.position.z.checked_add(offset).map(|z| Location {
                position: Position {
                    z,
                    ..location.position
                },
                ..location
            })
        }));
        self.with_recovery_transition(false, |candidate| {
            candidate
                .world
                .place_door(location, id, open, height)
                .map_err(|_| GameError::InvalidLocation)?;
            candidate.door_ids.reserve(id)?;
            candidate.reconcile_holds_for_actors(affected)?;
            Ok(id)
        })
    }
    /// Whether an actor or ground object is in any cell of a door based at
    /// `base` and `height` cells tall.
    fn door_obstructed(&self, base: Location, height: u8) -> bool {
        (0..i32::from(height)).any(|cells| {
            let Some(z) = base.position.z.checked_add(cells) else {
                return false;
            };
            let cell = Location {
                position: Position { z, ..base.position },
                ..base
            };
            self.occupied(cell) || self.items.at(ItemLocation::Ground(cell)).next().is_some()
        })
    }
    pub fn door_reachable_from(&self, from: Location, door: Location) -> bool {
        Direction::HORIZONTAL.into_iter().any(|direction| {
            self.reach(from, direction)
                .is_some_and(|(to, _)| to == door)
        })
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Authorized setup relocation; preserves recovery time and reveals the destination.
    pub fn teleport(&mut self, id: ActorId, location: Location) -> Result<(), GameError> {
        if !self.actors.contains_key(&id) {
            return Err(GameError::UnknownActor);
        }
        if !self.world.walkable(location) {
            return Err(GameError::InvalidLocation);
        }
        if !self.body_fits(id, location, 0, &self.actors[&id].body) {
            return Err(GameError::Occupied);
        }
        // A frozen actor's time stands at its freeze; syncing below shifts it.
        let clock = self.actor_clock(id);
        let mut outcome = self.settled_actor_outcome(id)?;
        outcome.entry_cause = floor_activation::EntryCause::Teleport;
        outcome.discard(clock)?;
        let actor = &mut outcome.state;
        actor.location = location;
        actor.orientation = 0;
        actor.motion = MotionState::default();
        actor.visited.insert(location.region);
        // Entry population may fail after relocation or a successful spawn
        // prefix, even when no actor owns contextual recovery. Keep that work
        // inside the same candidate boundary as recovery reconciliation.
        let population_entry =
            self.population_participates_in_entry(id, location) || self.unique_retrieval.is_some();
        let prepared = self.prepare_actor_outcome(outcome)?;
        let changes_lifecycle = self.actor_frozen(id)
            != (self.region_state(location.region) == Some(RegionState::Frozen));
        let requires_candidate = self.has_discovery_cues()
            || population_entry
            || changes_lifecycle
            || prepared.emits_events()
            || prepared.creature().is_some_and(|creature| {
                creature.derived().contextual_health_recovery()
                    || creature.polymorph_return_pending()
            });
        self.with_recovery_transition(requires_candidate, |candidate| {
            if !candidate.host_region_continuation {
                candidate.begin_retrieval_transaction();
            }
            candidate.publish_actor_outcome_after_search(prepared)?;
            candidate.sync_actor_lifecycle(id)
        })
    }

    /// Set the asset clients draw an actor with.
    pub fn set_actor_asset(&mut self, id: ActorId, asset: Option<String>) -> Result<(), GameError> {
        let mut edit = self.actors.get_mut(&id).ok_or(GameError::UnknownActor)?;
        let actor: &mut Actor = &mut edit;
        actor.asset = asset;
        if let Some(combat) = &actor.combat {
            self.content
                .dress_actor(self.seed, &combat.identity.faction, &mut actor.asset);
        }
        Ok(())
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn connect_area(
        &mut self,
        passage: Passage,
        turns: u8,
        width: u16,
        height: u16,
    ) -> Result<(), GameError> {
        self.world
            .connect_area(passage, turns, width, height)
            .map_err(|_| GameError::InvalidLocation)
    }

    /// Establish a terrain-preserving join across horizontal region faces.
    pub fn connect_boundary_area(
        &mut self,
        passage: Passage,
        turns: u8,
        width: u16,
        height: u16,
    ) -> Result<(), GameError> {
        self.world
            .connect_boundary_area(passage, turns, width, height)
            .map_err(|_| GameError::InvalidLocation)
    }

    pub fn add_region(&mut self, region: Region) -> Result<(), GameError> {
        self.with_recovery_transition(false, |candidate| {
            // Replacing known absent metadata can change membership bounds.
            // Ordinary new regions and residency changes preserve root proofs.
            if candidate.world.knows_region(region.id) {
                candidate.map_validation = Default::default();
            }
            candidate
                .world
                .add_region(region)
                .map_err(|_| GameError::InvalidLocation)
        })
    }

    pub fn add_chamber(&mut self, region: Region) -> Result<(), GameError> {
        self.with_recovery_transition(false, |candidate| {
            // Replacing known absent metadata can change membership bounds.
            // Ordinary new regions and residency changes preserve root proofs.
            if candidate.world.knows_region(region.id) {
                candidate.map_validation = Default::default();
            }
            candidate
                .world
                .add_chamber(region)
                .map_err(|_| GameError::InvalidLocation)
        })
    }

    pub fn connect(&mut self, passage: Passage, quarter_turns: u8) -> Result<(), GameError> {
        self.with_recovery_transition(false, |candidate| {
            candidate
                .world
                .connect(passage, quarter_turns)
                .map_err(|_| GameError::InvalidLocation)
        })
    }

    pub fn connect_named_stair(
        &mut self,
        from: Location,
        direction: Direction,
        to: tor_world::NamedAnchor,
    ) -> Result<(), GameError> {
        self.with_recovery_transition(false, |candidate| {
            candidate
                .world
                .connect_named_stair(from, direction, to)
                .map_err(|_| GameError::InvalidLocation)
        })
    }

    pub fn register_named_anchors(
        &mut self,
        region: RegionId,
        anchors: BTreeMap<String, tor_world::Position>,
    ) -> Result<(), GameError> {
        self.world
            .register_named_anchors(region, anchors)
            .map_err(|_| GameError::InvalidLocation)
    }

    /// Map-authoring metadata; no action time, names, boundaries or travel rules.
    /// A place hint the character learns by this authored name.
    pub fn set_named_place_hint(
        &mut self,
        location: Location,
        name: &str,
    ) -> Result<(), GameError> {
        if !places::valid_name(name) {
            return Err(GameError::InvalidLocation);
        }
        self.world
            .set_named_place_hint(location, name)
            .map_err(|_| GameError::InvalidLocation)
    }

    pub fn set_place_hint(&mut self, location: Location, present: bool) -> Result<(), GameError> {
        self.world
            .set_place_hint(location, present)
            .map_err(|_| GameError::InvalidLocation)
    }

    /// Process-local geometry witness for derived backend work. Lighting and
    /// entity motion do not change it; terrain, doors and topology do.
    pub fn geometry_snapshot(&self) -> tor_world::GeometrySnapshot {
        self.world.geometry_snapshot()
    }

    pub fn set_region_light(&mut self, region: RegionId, lit: bool) -> Result<(), GameError> {
        self.with_recovery_transition(false, |candidate| {
            candidate
                .world
                .set_region_light(region, lit)
                .map_err(|_| GameError::InvalidLocation)
        })
    }
    pub fn set_cell_light(&mut self, at: Location, lit: bool) -> Result<(), GameError> {
        self.with_recovery_transition(false, |candidate| {
            candidate
                .world
                .set_cell_light(at, lit)
                .map_err(|_| GameError::InvalidLocation)
        })
    }

    pub fn set_wall(&mut self, location: Location, wall: bool) -> Result<(), GameError> {
        self.set_wall_with_exposure(location, wall, None)
    }

    pub fn set_wall_with_exposure(
        &mut self,
        location: Location,
        wall: bool,
        exposure: Option<&tor_world::FaceOverride>,
    ) -> Result<(), GameError> {
        if wall
            && (self.occupied(location)
                || self
                    .items
                    .at(ItemLocation::Ground(location))
                    .next()
                    .is_some())
        {
            return Err(GameError::InvalidLocation);
        }
        let affected = self.hold_geometry_candidates([location]);
        self.with_recovery_transition(false, |candidate| {
            candidate
                .world
                .set_wall_with_exposure(location, wall, exposure)
                .map_err(|_| GameError::InvalidLocation)?;
            candidate.reconcile_holds_for_actors(affected)
        })
    }

    pub fn set_face_override(
        &mut self,
        location: Location,
        local_face: u8,
        override_: tor_world::FaceOverride,
    ) -> Result<(), GameError> {
        self.with_recovery_transition(false, |candidate| {
            candidate
                .world
                .set_face_override(location, local_face, override_)
                .map_err(|_| GameError::InvalidLocation)
        })
    }

    /// Store authoritative semantic biome/atmosphere styles for `region`.
    pub fn set_region_styles(&mut self, region: RegionId, styles: tor_world::RegionStyles) {
        self.world.set_region_styles(region, styles);
    }

    /// Authoritative semantic style table for `region`, if populated.
    pub fn region_styles(&self, region: RegionId) -> Option<&tor_world::RegionStyles> {
        self.world.region_styles(region)
    }

    /// Resolve the authoritative semantic style at `location`, if owned by `World`.
    pub fn style_at(&self, location: Location) -> Option<&tor_world::RegionStyle> {
        self.world.style_at(location)
    }

    /// Resolve the local style palette index at `location`, if owned by `World`.
    pub fn style_index_at(&self, location: Location) -> Option<u8> {
        self.world.style_index_at(location)
    }

    /// Return the unit gravity axis at `location` rotated into `actor`'s
    /// observation frame (`None` when the region has no gravity).
    pub fn observer_unit_gravity(&self, actor: ActorId, location: Location) -> Option<[i8; 3]> {
        let orientation = self.actors.get(&actor).map(|a| a.orientation).unwrap_or(0);
        self.occurrence_unit_gravity(location, orientation)
    }

    /// Resolve the unit gravity direction at `location` transformed into an
    /// observer frame via `rotation` (observer-to-local rotation, as stored on
    /// `SightCell::rotation`).
    pub fn occurrence_unit_gravity(&self, location: Location, rotation: u8) -> Option<[i8; 3]> {
        tor_world::observer_unit_gravity(self.world.gravity(location), rotation)
    }

    pub fn gravity_snapshot(&self) -> tor_world::GravitySnapshot {
        self.world.gravity_snapshot()
    }

    /// Check, in debug builds, what every committed game guarantees: no
    /// work is left queued for a later transaction, so a transaction's
    /// queues hold only its own work, and every reconciliation that visits
    /// only a transaction's touched actors agrees with a sweep.
    /// [Read sets](read_set) rely on it. [`Game::commit_settled`] calls it.
    pub fn debug_assert_settled(&self) {
        #[cfg(debug_assertions)]
        read_set::unrecorded(|| {
            diagnostics::uncounted(|| {
                assert!(
                    self.actors.drained(),
                    "a transaction committed with queued work"
                );
                assert_eq!(
                    self.unsettled_carried_hunger(),
                    [],
                    "a transaction committed with unsettled carried hunger"
                );
            });
        });
    }

    /// Stable ordering: earliest ready time, then actor identity. Frozen
    /// actors never act.
    pub fn next_actor(&self) -> Option<ActorId> {
        if !self.arena_execution_enabled() {
            return None;
        }
        self.next_scheduled_actor()
    }

    /// When [`Game::next_actor`] is ready to decide. Like the identity, this
    /// is a question about when work happens next, which the scheduler
    /// answers in commit order, so it belongs to no transaction's read set.
    pub(crate) fn next_decision_ready_at(&self) -> Option<u64> {
        let id = self.next_actor()?;
        Some(crate::read_set::schedule(|| self.actors[&id].ready_at))
    }

    /// Read-only scheduler identity, including while an arena is paused.
    /// This grants no permission to execute work.
    pub fn next_scheduled_actor(&self) -> Option<ActorId> {
        let _diagnostic_span = crate::diagnostics::spans::span("scheduler");
        if self.run_outcome().terminal {
            return None;
        }
        crate::read_set::schedule(|| self.memoized_next_scheduled_actor())
    }

    /// The canonical scan behind [`Game::next_scheduled_actor`].
    fn scan_next_scheduled_actor(&self) -> Option<ActorId> {
        crate::diagnostics::scheduler_scan();
        if let Some(id) = self.combat.input_boundaries.keys().find(|id| {
            self.actors
                .get(id)
                .is_some_and(|a| a.alive() && a.ready_at <= self.tick)
                && !self.actor_frozen(**id)
                && self.actors[id]
                    .natural_rest
                    .as_ref()
                    .is_none_or(|rest| !rest.phase.sleeping())
                && self.condition_allows_voluntary_input(**id)
        }) {
            return Some(*id);
        }
        self.actors
            .iter()
            .filter(|(id, actor)| self.schedulable(**id, actor))
            .min_by_key(|(id, actor)| (actor.ready_at, **id))
            .map(|(id, _)| *id)
    }

    /// Whether the scheduler may choose `actor` by its ready time.
    fn schedulable(&self, id: ActorId, actor: &Actor) -> bool {
        actor.alive()
            && actor.pending.as_ref().is_none_or(|p| !p.active)
            && !self.actor_frozen(id)
            && actor
                .natural_rest
                .as_ref()
                .is_none_or(|rest| !rest.phase.sleeping())
            && self.condition_allows_voluntary_input(id)
    }

    /// The actors the scheduler would choose for the next `count` turns if
    /// no turn changed anyone's readiness: [`Game::next_scheduled_actor`],
    /// then the other schedulable actors by ready time and identity. For
    /// measurement: a turn usually changes its own actor's readiness, and can
    /// change others', so later entries are only a prediction.
    pub fn predicted_turns(&self, count: usize) -> Vec<ActorId> {
        crate::read_set::schedule(|| {
            let Some(first) = self.next_scheduled_actor().filter(|_| count > 0) else {
                return Vec::new();
            };
            let mut rest: Vec<(u64, ActorId)> = self
                .actors
                .iter()
                .filter(|(id, actor)| **id != first && self.schedulable(**id, actor))
                .map(|(id, actor)| (actor.ready_at, *id))
                .collect();
            rest.sort_unstable();
            std::iter::once(first)
                .chain(rest.into_iter().map(|(_, id)| id))
                .take(count)
                .collect()
        })
    }

    fn occupied(&self, location: Location) -> bool {
        self.actors
            .at(&self.world, location)
            .keys()
            .any(|id| self.actors[id].alive())
    }
}

#[cfg(test)]
mod sharing_tests {
    use super::*;
    use tor_world::Position;
    #[test]
    fn snapshots_share_unchanged_world_items_and_navigation_but_isolate_mutations() {
        let mut game = Game::two_room(42, crate::test_creatures::content());
        let location = Location {
            region: RegionId(1),
            position: Position { x: 1, y: 1, z: 0 },
        };
        let actor = game
            .spawn_actor(location, NonZeroU64::new(100).unwrap())
            .unwrap();
        game.refresh_navigation();
        let original = game.clone();
        game.act(actor, Action::Wait).unwrap();
        game.refresh_navigation();
        assert!(game.world.shares_storage(&original.world));
        assert!(game.items.shares_storage(&original.items));
        assert!(game.navigation[&actor].shares_storage(&original.navigation[&actor]));
        game.place_item(
            location,
            "item.test.new-token".parse().unwrap(),
            "new token".into(),
        )
        .unwrap();
        assert_ne!(game.items, original.items);
        assert!(game.world.shares_storage(&original.world));
        let scene = game.scene(actor).unwrap();
        let observation = game.observe(actor).unwrap();
        let counts = diagnostics::work_counts();
        let (combined, projected) = game.observe_scene(actor).unwrap();
        let after = diagnostics::work_counts();
        assert_eq!(
            after.scenes - counts.scenes,
            0,
            "reuse the unchanged projected scene"
        );
        assert_eq!(after.observations - counts.observations, 1);
        assert_eq!(combined, observation);
        assert_eq!(projected, scene);
    }

    /// Every command copies the game more than once. The per-actor tables and
    /// run configuration must follow those copies without being duplicated,
    /// and a write must detach only the table it changes.
    #[test]
    fn copies_share_per_actor_tables_and_hostility_until_one_is_written() {
        use crate::perception::contract_fixtures::{fixture, OWNER, SUBJECT};
        let mut game = fixture(&[], &[]);
        game.configure_ai(SUBJECT, crate::ai::AiProfile::default())
            .unwrap();
        game.configure_run(
            OWNER,
            BTreeSet::from([OWNER]),
            BTreeMap::from([("monsters".into(), BTreeSet::from(["heroes".into()]))]),
        )
        .unwrap();
        game.refresh_navigation();
        let shared = |a: &Game, b: &Game| {
            [
                a.combat.ai.shares_storage(&b.combat.ai),
                a.combat.hostility.shares_storage(&b.combat.hostility),
                a.navigation.shares_storage(&b.navigation),
                a.explored_maps.shares_storage(&b.explored_maps),
            ]
        };

        let original = game.clone();
        assert_eq!(shared(&game, &original), [true; 4]);

        let mut copy = game.clone();
        copy.act(OWNER, Action::Wait).unwrap();
        assert!(
            copy.combat
                .hostility
                .shares_storage(&original.combat.hostility),
            "an ordinary action leaves run configuration shared"
        );

        let mut copy = game.clone();
        copy.configure_ai(OWNER, crate::ai::AiProfile::default())
            .unwrap();
        assert_eq!(shared(&copy, &original), [false, true, true, true]);
        assert_eq!(game, original, "the write stays in its own copy");
        assert_eq!(shared(&game, &original), [true; 4]);
    }
}

#[cfg(test)]
extern crate self as tor_simulation;

#[cfg(test)]
#[path = "../test_support/creatures.rs"]
mod test_creatures;

#[cfg(test)]
mod behavior_tests;

#[cfg(test)]
mod discovery_time_tests;

#[cfg(test)]
mod livery_tests;
#[cfg(test)]
mod worn_view_tests;
