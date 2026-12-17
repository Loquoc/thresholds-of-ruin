//! Backend-only journal and developer setup types. Never sent to a frontend.
pub use crate::actions::{
    AbilityAim, AbilityInvocation, Action, Direction, SelectedSupply, SupplySelection,
    WeaponSelection,
};
pub use crate::transfer_journal::{TransferEffect, TransferJournal};
use serde::{Deserialize, Serialize};
use tor_protocol::{
    ActorId, Anchor, AnnotationCategory, Audience, Author, BranchId, ClientSource, EntryId,
};

fn required_option<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(d)
}

/// Durable causal anchor. The boundary identity is backend-only; the public
/// snapshot capability never reveals another actor's journal entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RecordedAnchor {
    State {
        #[serde(with = "crate::storage::schema::snapshot_id")]
        snapshot: tor_protocol::SnapshotId,
        #[serde(with = "crate::storage::schema::optional_entry_ref")]
        boundary: Option<EntryId>,
    },
    Entry {
        #[serde(with = "crate::storage::schema::entry_ref")]
        id: EntryId,
    },
}

impl RecordedAnchor {
    pub fn to_public(&self) -> Anchor {
        match self {
            Self::State { snapshot, .. } => Anchor::State {
                snapshot: snapshot.clone(),
            },
            Self::Entry { id } => Anchor::Entry { id: id.clone() },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Position {
    pub region: u64,
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionView {
    pub id: u64,
    pub name: String,
    pub width: i32,
    pub depth: i32,
    pub height: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    /// Permanently end a live, opted-in Rogue run without playing a turn.
    ConfirmRogueQuit {
        expected_boundary: u64,
    },
    ResumeIntention {
        expected_boundary: u64,
        #[serde(with = "crate::storage::schema::entry_ref")]
        admission: EntryId,
    },
    CancelIntention {
        expected_boundary: u64,
        #[serde(with = "crate::storage::schema::entry_ref")]
        admission: EntryId,
        #[serde(with = "crate::storage::schema::optional_direction")]
        step: Option<Direction>,
    },
    AdmitIntention {
        expected_boundary: u64,
        #[serde(with = "crate::storage::schema::Action")]
        action: Action,
    },
    PausePreparation,
    RenamePlace {
        expected_boundary: u64,
        #[serde(deserialize_with = "required_option")]
        display_basis: Option<u64>,
        key: String,
        name: String,
    },
    Travel {
        expected_boundary: u64,
        #[serde(deserialize_with = "required_option")]
        display_basis: Option<u64>,
        destination: String,
    },
    Wizard {
        expected_boundary: u64,
        #[serde(deserialize_with = "required_option")]
        display_basis: Option<u64>,
        operation: WizardOperation,
    },
    /// Low-level direct action with no admitted ownership. Finite-item work
    /// (including Drink) and resource-paid abilities use AdmitIntention.
    /// The public wire Act command already maps to that admitted path.
    Act {
        expected_boundary: u64,
        #[serde(with = "crate::storage::schema::Action")]
        action: Action,
    },
    Annotate {
        #[serde(with = "crate::storage::schema::Anchor")]
        anchor: Anchor,
        text: String,
        #[serde(
            default,
            skip_serializing_if = "Vec::is_empty",
            with = "crate::storage::schema::attachments"
        )]
        attachments: Vec<tor_protocol::AttachmentMetadata>,
        #[serde(default)]
        #[serde(with = "crate::storage::schema::ClientSource")]
        source: ClientSource,
        #[serde(default)]
        #[serde(with = "crate::storage::schema::Audience")]
        audience: Audience,
        #[serde(default)]
        #[serde(with = "crate::storage::schema::AnnotationCategory")]
        category: AnnotationCategory,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    /// Private knowledge mutation; observations disclose only the learned family.
    TrapExamined {
        trap: u64,
    },
    /// The actor returned to its home plane.
    PlaneReturned,
    /// Private paid-choice outcome; no item identity or charge data is public history.
    IdentificationResolved {
        choice: tor_simulation::IntentionId,
        #[serde(deserialize_with = "required_option")]
        item: Option<u64>,
    },
    EscapeStarted {
        hold: tor_simulation::HoldId,
    },
    /// Private lifecycle markers; exact operands stay in the owning journal action.
    GrowthSourceChosen,
    IntellectExpertiseChosen,
    Purchased,
    RespecStarted,
    AbilityStarted {
        #[serde(with = "crate::storage::schema::actor_reference_kind")]
        reference: tor_simulation::perception::ActorReferenceKind,
        #[serde(with = "crate::storage::schema::ability_id")]
        id: tor_simulation::content_ids::AbilityId,
        name: String,
        #[serde(with = "crate::storage::schema::ActorId")]
        target: ActorId,
    },
    PreparationPaused,
    ItemStarted {
        #[serde(with = "crate::storage::schema::Action")]
        action: Action,
    },
    DoorChanged {
        door: u64,
        open: bool,
    },
    Moved {
        from: Position,
        to: Position,
    },
    Crumbled {
        item: u64,
        quantity: u64,
    },
    Taken {
        item: u64,
        result: u64,
        quantity: u64,
    },
    Dropped {
        item: u64,
        result: u64,
        quantity: u64,
    },
    /// One action, not one history record per selected item.
    BatchTransferred {
        effects: TransferJournal,
    },
    /// The actor took the scenario's exit; scripts decide what it means.
    Escaped,
    Waited,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WizardItem {
    Token,
    Tablet,
}

/// Backend-only advancement choices. Public owner ordinals are one-based.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CreatureAdvancement {
    AddHitDie {
        source: crate::creature_authoring::HitDieSource,
    },
    Train {
        owner: u64,
        skill: crate::creature_authoring::Skill,
    },
    IncreaseAttribute {
        owner: u64,
        attribute: crate::creature_authoring::Attribute,
    },
    SelectExpertise {
        owner: u64,
        expertise: String,
    },
    SelectTalent {
        owner: u64,
        talent: crate::creature_authoring::Talent,
    },
    ReplacePurchase {
        owner: u64,
        purchase: u16,
        replacement: PurchaseReplacement,
    },
}
/// Independent saved command input, never a persisted simulation preview.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PurchaseReplacement {
    Refund {},
    SkillRank { pool: String, skill: String },
    Talent { pool: String, talent: String },
    Expertise { pool: String, expertise: String },
}

/// Resolve the selected character at execution and replay, not during parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WizardActorTarget {
    Selected {},
    Actor {
        #[serde(with = "crate::storage::schema::ActorId")]
        id: ActorId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WizardConditionOutcome {
    Applied,
    Refreshed,
    Stacked,
    Immune,
    Evicted,
    Reserved,
    Unchanged,
    Cleared,
    NotActive,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum WizardOperation {
    RestoreResource {
        target: WizardActorTarget,
        resource: tor_simulation::resources::Resource,
        amount: std::num::NonZeroU32,
    },
    ApplyCondition {
        target: WizardActorTarget,
        condition: tor_simulation::content_ids::ConditionId,
        ticks: tor_simulation::rules::ConditionTicks,
        #[serde(deserialize_with = "required_option")]
        source: Option<WizardActorTarget>,
    },
    ClearCondition {
        target: WizardActorTarget,
        condition: tor_simulation::content_ids::ConditionId,
    },
    AdvanceCreature {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        advancement: CreatureAdvancement,
    },
    SetCreatureTemplate {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        template: String,
        enabled: bool,
    },
    RemoveCreatureHitDie {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
    },
    ArenaControl {
        paused: bool,
        advance: u64,
    },
    SetGravity {
        region: u64,
        vector: [i32; 3],
    },
    SetCellGravity {
        position: Position,
        vector: [i32; 3],
    },
    SetBody {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        cells: Vec<[i32; 3]>,
        eye: [i32; 3],
        mass: u32,
    },
    SetVelocity {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        velocity: [i64; 3],
    },
    ConnectPortal {
        from: Position,
        #[serde(with = "crate::storage::schema::Direction")]
        direction: Direction,
        to: Position,
        rotation: u8,
        width: u16,
        height: u16,
    },
    IdentifyItem {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        item: u64,
    },
    PlaceChamber {
        region: RegionView,
    },
    PlaceDoor {
        position: Position,
        open: bool,
        /// Cells tall; a door must exactly fill its opening.
        height: u8,
    },
    ConnectArea {
        from: Position,
        #[serde(with = "crate::storage::schema::Direction")]
        direction: Direction,
        to: Position,
        quarter_turns: u8,
        width: u16,
        height: u16,
    },
    PlaceRoom {
        region: RegionView,
    },
    Connect {
        from: Position,
        #[serde(with = "crate::storage::schema::Direction")]
        direction: Direction,
        to: Position,
        quarter_turns: u8,
    },
    SetPlaceHint {
        position: Position,
        present: bool,
    },
    SetWall {
        position: Position,
        wall: bool,
    },
    PlaceItem {
        kind: WizardItem,
        position: Position,
    },
    GiveItem {
        target: WizardActorTarget,
        #[serde(deserialize_with = "required_option")]
        identity: Option<String>,
        #[serde(deserialize_with = "required_option")]
        appearance: Option<String>,
        #[serde(deserialize_with = "required_option")]
        recipe: Option<String>,
    },
    SpawnItem {
        position: Position,
        #[serde(deserialize_with = "required_option")]
        identity: Option<String>,
        #[serde(deserialize_with = "required_option")]
        appearance: Option<String>,
        #[serde(deserialize_with = "required_option")]
        recipe: Option<String>,
    },
    SpawnCreature {
        selector: String,
        position: Position,
        #[serde(deserialize_with = "required_option")]
        depth: Option<u32>,
    },
    SpawnActor {
        position: Position,
        turn_ticks: u64,
    },
    Teleport {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        position: Position,
    },
    /// Restore the state after this retained action/setup entry; None is the initial state.
    Rewind {
        #[serde(with = "crate::storage::schema::optional_entry_ref")]
        target: Option<EntryId>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum WizardResult {
    ResourceRestored {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        resource: tor_simulation::resources::Resource,
        restored: u32,
    },
    ConditionChanged {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        condition: tor_simulation::content_ids::ConditionId,
        outcome: WizardConditionOutcome,
    },
    CreatureAdvanced {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        advancement: CreatureAdvancement,
    },
    CreatureTemplateSet {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        template: String,
        enabled: bool,
    },
    CreatureHitDieRemoved {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
    },
    ArenaControlled {
        paused: bool,
        advance: u64,
    },
    PhysicsSet,
    ItemIdentified,
    DoorPlaced {
        door: u64,
    },
    RoomPlaced {
        region: u64,
    },
    Connected,
    WallSet,
    PlaceHintSet,
    ItemGiven {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        item: u64,
    },
    ItemPlaced {
        item: u64,
    },
    CreatureSpawned {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
        selector: String,
        #[serde(deserialize_with = "required_option")]
        depth: Option<u32>,
        #[serde(deserialize_with = "required_option")]
        carried_item: Option<u64>,
    },
    ActorSpawned {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
    },
    Teleported {
        #[serde(with = "crate::storage::schema::ActorId")]
        actor: ActorId,
    },
    Rewound {
        #[serde(with = "crate::storage::schema::BranchId")]
        from_branch: BranchId,
        #[serde(with = "crate::storage::schema::BranchId")]
        branch: BranchId,
        tick: u64,
        #[serde(with = "crate::storage::schema::ActorId")]
        next_actor: ActorId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentionChange {
    Suspended,
    Resumed,
    Cancelled,
    Escaped { direction: Direction },
}

/// A simulation refusal is reproducible. A host rollback discards the unpublished
/// candidate and retires the selected human admission in the committed world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureCause {
    Simulation,
    HostRollback,
}

/// Proven, disclosed detail from a committed intention failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordedRefusal {
    PickupStackCapacity,
    TransferQuantityUnavailable,
    TransferItemUnavailable,
    Unfunded,
}

impl RecordedRefusal {
    // Use the same sanitized facts for a direct/live refusal and for History.
    // Never keep an item target, another actor's action, or the internal error.
    pub(crate) fn for_transfer_error(error: tor_simulation::GameError) -> Option<Self> {
        match error {
            tor_simulation::GameError::StackQuantityOverflow => Some(Self::PickupStackCapacity),
            tor_simulation::GameError::InvalidQuantity => Some(Self::TransferQuantityUnavailable),
            tor_simulation::GameError::ItemUnavailable => Some(Self::TransferItemUnavailable),
            _ => None,
        }
    }

    pub(crate) fn for_ability_error(error: tor_simulation::GameError) -> Option<Self> {
        use tor_simulation::{abilities::RuleError, GameError};
        match error {
            GameError::Rule(RuleError::Unfunded) => Some(Self::Unfunded),
            _ => None,
        }
    }

    pub(crate) fn intention_status(self) -> Option<tor_protocol::IntentionFailure> {
        match self {
            Self::Unfunded => Some(tor_protocol::IntentionFailure::Unfunded),
            _ => None,
        }
    }

    pub(crate) fn player_message(self) -> std::borrow::Cow<'static, str> {
        match self {
            Self::PickupStackCapacity => {
                "The destination stack cannot hold the selected amount. Try a smaller amount."
                    .into()
            }
            Self::TransferQuantityUnavailable => {
                "A selected quantity is unavailable. Check the amounts and try again.".into()
            }
            Self::TransferItemUnavailable => {
                "A selected item is unavailable. Refresh the selection and try again.".into()
            }
            Self::Unfunded => tor_protocol::IntentionFailure::Unfunded.message().into(),
        }
    }

    pub(crate) fn applies_to(self, work: AdmittedWork<'_>) -> bool {
        match self {
            Self::Unfunded => {
                matches!(work, AdmittedWork::Human(Action::UseAbility { .. }))
            }
            Self::PickupStackCapacity
            | Self::TransferQuantityUnavailable
            | Self::TransferItemUnavailable => {
                let (AdmittedWork::Human(Action::TransferBatch(batch))
                | AdmittedWork::AutomaticPickup(Action::TransferBatch(batch))) = work
                else {
                    return false;
                };
                self != Self::PickupStackCapacity || batch.taking()
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JournalContent {
    /// Owner-confirmed abandon; distinct from time-consuming actions and saves.
    RogueQuit {},
    /// Resumed execution of existing attack progress, under its original admission.
    IntentionContinued {
        #[serde(with = "crate::storage::schema::entry_ref")]
        admission: EntryId,
        intention: tor_simulation::IntentionId,
        #[serde(with = "crate::storage::schema::Action")]
        action: Action,
        event: Event,
    },
    IntentionContinuationFailed {
        #[serde(with = "crate::storage::schema::entry_ref")]
        admission: EntryId,
        intention: tor_simulation::IntentionId,
        cause: FailureCause,
    },
    IntentionChanged {
        #[serde(with = "crate::storage::schema::entry_ref")]
        admission: EntryId,
        intention: tor_simulation::IntentionId,
        #[serde(with = "crate::storage::schema::IntentionChange")]
        change: IntentionChange,
    },
    /// The scheduler started this action. Attack impacts may resolve later.
    IntentionStarted {
        #[serde(with = "crate::storage::schema::entry_ref")]
        admission: EntryId,
        intention: tor_simulation::IntentionId,
        #[serde(with = "crate::storage::schema::Action")]
        action: Action,
        event: Event,
    },
    /// Execution revalidation failed; no substitute action was selected.
    IntentionFailed {
        #[serde(with = "crate::storage::schema::entry_ref")]
        admission: EntryId,
        intention: tor_simulation::IntentionId,
        cause: FailureCause,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refusal: Option<RecordedRefusal>,
    },
    /// Native movement linked to an accepted journey, without a fabricated RPC.
    TravelIntentionAdmitted {
        intention: tor_simulation::IntentionId,
        #[serde(with = "crate::storage::schema::entry_ref")]
        journey: EntryId,
        step: u64,
        #[serde(with = "crate::storage::schema::Action")]
        action: Action,
        destination: tor_world::Location,
    },
    /// A perceived obstruction ended an accepted journey before its next
    /// step could be admitted. This is not an intention or a move.
    TravelStopped {
        #[serde(with = "crate::storage::schema::entry_ref")]
        journey: EntryId,
        step: u64,
        #[serde(with = "crate::storage::schema::Direction")]
        direction: Direction,
        destination: tor_world::Location,
        obstruction: tor_protocol::TravelObstruction,
    },
    /// A private pickup bound to the immediately preceding committed move.
    AutomaticPickupAdmitted {
        intention: tor_simulation::IntentionId,
        #[serde(with = "crate::storage::schema::entry_ref")]
        movement: EntryId,
        #[serde(with = "crate::storage::schema::Action")]
        action: Action,
        destination: tor_world::Location,
    },
    /// Receipt of accepted work, before its simulation effect. Not a history event.
    IntentionAdmitted {
        intention: tor_simulation::IntentionId,
        #[serde(with = "crate::storage::schema::Action")]
        action: Action,
        /// Exact private operand intent; never an RPC authority or public history field.
        human_operands: tor_simulation::HumanOperandBinding,
    },
    PlaceRenamed {
        key: String,
        name: String,
    },
    Travel {
        destination: String,
    },
    Wizard {
        operation: WizardOperation,
        validation: Option<bool>,
        result: WizardResult,
    },
    Action {
        #[serde(with = "crate::storage::schema::Action")]
        action: Action,
        event: Event,
    },
    Annotation {
        anchor: RecordedAnchor,
        #[serde(with = "crate::storage::schema::AnnotationCategory")]
        category: AnnotationCategory,
        text: String,
        #[serde(
            default,
            skip_serializing_if = "Vec::is_empty",
            with = "crate::storage::schema::attachments"
        )]
        attachments: Vec<tor_protocol::AttachmentMetadata>,
    },
}

/// Admission ownership remains explicit independently of its later chosen action.
#[derive(Clone, Copy)]
pub(crate) enum AdmittedWork<'a> {
    Human(&'a Action),
    AutonomousDecision,
    Travel(&'a Action, tor_world::Location),
    AutomaticPickup(&'a Action),
}

impl AdmittedWork<'_> {
    pub(crate) fn origin(self) -> tor_simulation::IntentionOrigin {
        match self {
            Self::Human(_) => tor_simulation::IntentionOrigin::Human,
            Self::AutonomousDecision => tor_simulation::IntentionOrigin::Autonomous,
            Self::Travel(_, _) => tor_simulation::IntentionOrigin::Travel,
            Self::AutomaticPickup(_) => tor_simulation::IntentionOrigin::AutomaticPickup,
        }
    }

    pub(crate) fn matches_intention(self, queued: &tor_simulation::QueuedIntention) -> bool {
        queued.origin == self.origin()
            && self.matches(queued.work.clone())
            && match self {
                Self::Travel(_, destination) => queued
                    .movement_context
                    .is_some_and(|context| context.destination() == destination),
                _ => true,
            }
    }

    pub(crate) fn matches(self, work: tor_simulation::IntentionWork) -> bool {
        match self {
            Self::Human(action) => {
                let original = crate::adapt::action(action);
                work == tor_simulation::IntentionWork::Action(original.clone())
                    || matches!(work, tor_simulation::IntentionWork::ResumePreparation { work } if work.action() == original)
            }
            Self::AutonomousDecision => work == tor_simulation::IntentionWork::AiDecision,
            Self::Travel(action, _) | Self::AutomaticPickup(action) => {
                work == tor_simulation::IntentionWork::Action(crate::adapt::action(action))
            }
        }
    }
}

impl JournalContent {
    pub(crate) fn is_host_rollback(&self) -> bool {
        matches!(
            self,
            Self::IntentionFailed {
                cause: FailureCause::HostRollback,
                ..
            } | Self::IntentionContinuationFailed {
                cause: FailureCause::HostRollback,
                ..
            }
        )
    }

    /// Exact advancement operations belong to receipts/replay and owner queries,
    /// never ordinary attached-observer history or its pagination anchors.
    pub(crate) fn private_advancement(&self) -> bool {
        matches!(self, Self::Action { action, .. } | Self::IntentionStarted { action, .. }
            | Self::IntentionContinued { action, .. } if action.advancement_basis().is_some())
    }

    pub(crate) fn admission(&self) -> Option<(tor_simulation::IntentionId, AdmittedWork<'_>)> {
        match self {
            Self::IntentionAdmitted {
                intention, action, ..
            } => Some((*intention, AdmittedWork::Human(action))),
            Self::TravelIntentionAdmitted {
                intention,
                action,
                destination,
                ..
            } => Some((*intention, AdmittedWork::Travel(action, *destination))),
            Self::AutomaticPickupAdmitted {
                intention, action, ..
            } => Some((*intention, AdmittedWork::AutomaticPickup(action))),
            _ => None,
        }
    }
    pub(crate) fn rewindable(&self) -> bool {
        match self {
            Self::IntentionAdmitted { .. }
            | Self::TravelIntentionAdmitted { .. }
            | Self::TravelStopped { .. }
            | Self::AutomaticPickupAdmitted { .. }
            | Self::IntentionFailed { .. }
            | Self::IntentionContinuationFailed { .. }
            | Self::IntentionChanged {
                change:
                    IntentionChange::Suspended | IntentionChange::Resumed | IntentionChange::Cancelled,
                ..
            }
            | Self::RogueQuit { .. }
            | Self::Annotation { .. } => false,
            Self::IntentionChanged {
                change: IntentionChange::Escaped { .. },
                ..
            }
            | Self::IntentionStarted { .. }
            | Self::IntentionContinued { .. }
            | Self::Action { .. }
            | Self::Wizard { .. }
            | Self::Travel { .. }
            | Self::PlaceRenamed { .. } => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntentionEndKind {
    Resolved,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntentionEnd {
    #[serde(with = "crate::storage::schema::ActorId")]
    pub actor: ActorId,
    pub intention: tor_simulation::IntentionId,
    pub kind: IntentionEndKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntentionSuspension {
    #[serde(with = "crate::storage::schema::ActorId")]
    pub actor: ActorId,
    pub intention: tor_simulation::IntentionId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEntry {
    /// Progress suspended by this action, admitted with its authoritative effects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub intention_suspensions: Vec<IntentionSuspension>,
    /// Terminal work facts admitted atomically with this record's state effects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub intention_ends: Vec<IntentionEnd>,
    /// Derived from the save's entry keys and the record's position; never
    /// stored (see `entry_ids`). Loading assigns it before replay.
    #[serde(skip, default = "crate::entry_ids::unassigned")]
    pub id: EntryId,
    #[serde(with = "crate::storage::schema::BranchId")]
    pub branch: BranchId,
    #[serde(with = "crate::storage::schema::ActorId")]
    pub actor: ActorId,
    pub tick: u64,
    #[serde(with = "crate::storage::schema::Author")]
    pub author: Author,
    #[serde(with = "crate::storage::schema::Audience")]
    pub audience: Audience,
    pub content: JournalContent,
}

impl JournalEntry {
    /// The intention this record admits. An AI turn admits its decision and
    /// resolves it in the same record, which therefore names itself as the
    /// admission (see [`Self::ai_turn`]).
    pub(crate) fn admission(&self) -> Option<(tor_simulation::IntentionId, AdmittedWork<'_>)> {
        self.content.admission().or_else(|| {
            self.ai_turn()
                .map(|intention| (intention, AdmittedWork::AutonomousDecision))
        })
    }

    /// The AI decision this record both admits and resolves: a start or
    /// failure whose admission is the record itself.
    pub(crate) fn ai_turn(&self) -> Option<tor_simulation::IntentionId> {
        match &self.content {
            JournalContent::IntentionStarted {
                admission,
                intention,
                ..
            }
            | JournalContent::IntentionFailed {
                admission,
                intention,
                ..
            } if *admission == self.id => Some(*intention),
            _ => None,
        }
    }

    pub fn visible_to(&self, actor: ActorId, user: &str) -> bool {
        !self.content.private_advancement()
            && !matches!(
                self.content,
                JournalContent::IntentionAdmitted { .. }
                    | JournalContent::TravelIntentionAdmitted { .. }
                    | JournalContent::AutomaticPickupAdmitted { .. }
                    | JournalContent::IntentionFailed { .. }
                    | JournalContent::IntentionContinuationFailed { .. }
                    | JournalContent::IntentionChanged { .. }
            )
            && self.actor == actor
            && (self.audience == Audience::Actor
                || match &self.author {
                    Author::User { user: owner } | Author::Frontend { user: owner, .. } => {
                        owner == user
                    }
                    Author::Backend { .. } => false,
                })
    }
}

#[cfg(test)]
mod rewind_boundary_tests {
    use super::*;

    #[test]
    fn cancellation_with_movement_is_gameplay_but_queue_controls_are_metadata() {
        let content = |change| JournalContent::IntentionChanged {
            admission: EntryId("admission".into()),
            intention: tor_simulation::IntentionId(1),
            change,
        };
        for change in [
            IntentionChange::Suspended,
            IntentionChange::Resumed,
            IntentionChange::Cancelled,
        ] {
            assert!(!content(change).rewindable());
        }
        assert!(content(IntentionChange::Escaped {
            direction: Direction::Down
        })
        .rewindable());
    }
    #[test]
    fn recorded_snapshot_anchor_retains_cause_without_disclosing_it() {
        let anchor = RecordedAnchor::State {
            snapshot: tor_protocol::SnapshotId("issued-snapshot".into()),
            boundary: Some(EntryId("private-causal-entry".into())),
        };
        let saved = serde_json::to_value(&anchor).unwrap();
        assert_eq!(
            serde_json::from_value::<RecordedAnchor>(saved.clone()).unwrap(),
            anchor
        );
        let public = serde_json::to_string(&anchor.to_public()).unwrap();
        assert!(public.contains("issued-snapshot"));
        assert!(!public.contains("private-causal-entry"));
        assert!(!public.contains("boundary"));
        let mut missing = saved;
        missing.as_object_mut().unwrap().remove("boundary");
        assert!(serde_json::from_value::<RecordedAnchor>(missing).is_err());
        let initial = RecordedAnchor::State {
            snapshot: tor_protocol::SnapshotId("initial".into()),
            boundary: None,
        };
        assert_eq!(
            serde_json::from_value::<RecordedAnchor>(serde_json::to_value(&initial).unwrap())
                .unwrap(),
            initial
        );
    }
}
