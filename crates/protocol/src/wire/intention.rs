//! Intention lifecycle and request receipts.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntentionPhase {
    Queued,
    Suspended,
    /// Existing attack preparation is paused; the queue slot remains available.
    Paused,
    Started,
    Resolved,
    Failed,
    Cancelled,
}

impl IntentionPhase {
    pub fn pending(self) -> bool {
        matches!(self, Self::Queued | Self::Suspended)
    }

    pub fn active(self) -> bool {
        self.pending() || matches!(self, Self::Started | Self::Paused)
    }

    pub fn can_follow(self, previous: Self) -> bool {
        match previous {
            Self::Queued => true,
            Self::Suspended => matches!(
                self,
                Self::Suspended | Self::Queued | Self::Failed | Self::Cancelled
            ),
            Self::Paused => matches!(
                self,
                Self::Paused | Self::Queued | Self::Resolved | Self::Failed | Self::Cancelled
            ),
            Self::Started => matches!(
                self,
                Self::Started | Self::Paused | Self::Resolved | Self::Failed | Self::Cancelled
            ),
            Self::Resolved | Self::Failed | Self::Cancelled => false,
        }
    }
}

/// An owner's attempted action, with no private target or item identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RollbackAction {
    Read,
    UseAbility,
    Escape,
    Advance,
    Equip,
    Light,
    Drink,
    Eat,
    Zap,
    Identify,
    ExamineTrap,
    SetDoor,
    Move,
    Take,
    Drop,
    Wait,
    ReturnPlane,
}

impl RollbackAction {
    pub fn description(self) -> &'static str {
        match self {
            Self::Read => "Reading the scroll",
            Self::UseAbility => "Using the ability",
            Self::Escape => "Escaping",
            Self::Advance => "Changing advancement",
            Self::Equip => "Changing equipment",
            Self::Light => "Changing the light",
            Self::Drink => "Drinking",
            Self::Eat => "Eating",
            Self::Zap => "Zapping the device",
            Self::Identify => "Identifying the item",
            Self::ExamineTrap => "Examining the trap",
            Self::SetDoor => "Using the door",
            Self::Move => "Moving",
            Self::Take => "Picking up the item",
            Self::Drop => "Dropping the item",
            Self::Wait => "Waiting",
            Self::ReturnPlane => "Returning",
        }
    }
}

/// A controlling player's own reason for a committed execution failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntentionFailure {
    Unfunded,
    CoolingDown,
    RolledBack(RollbackAction),
}

impl IntentionFailure {
    pub fn message(self) -> String {
        match self {
            Self::Unfunded => "You cannot pay the cost of this action.".into(),
            Self::CoolingDown => "This ability is still cooling down.".into(),
            Self::RolledBack(action) => format!(
                "{} failed. This attempt used no turn or item. You can choose another action.",
                action.description()
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntentionStatus {
    pub actor: ActorId,
    pub branch: BranchId,
    pub intention: IntentionId,
    pub entry_id: EntryId,
    pub phase: IntentionPhase,
}

impl IntentionStatus {
    pub fn valid_context(&self, actor: ActorId, branch: &BranchId) -> bool {
        self.actor == actor
            && &self.branch == branch
            && !self.intention.0.is_empty()
            && self.intention.0.len() <= 64
            && !self.entry_id.0.is_empty()
            && self.entry_id.0.len() <= 64
    }
}

/// Immediate operations finish at acknowledgement; gameplay is admitted first.
/// Admission context remains stable even when a retry follows a branch change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RequestReceipt {
    Immediate {
        actor: ActorId,
        branch: BranchId,
        entry_id: Option<EntryId>,
    },
    Admitted {
        actor: ActorId,
        branch: BranchId,
        intention: IntentionId,
        entry_id: EntryId,
        phase: IntentionPhase,
    },
}

impl RequestReceipt {
    /// The operation's original actor, including a receipt resolved by retry.
    pub fn actor(&self) -> ActorId {
        match self {
            Self::Immediate { actor, .. } | Self::Admitted { actor, .. } => *actor,
        }
    }

    /// Committed operations retain their original branch. A session response
    /// with no journal entry names the branch at its immediate completion.
    pub fn branch(&self) -> &BranchId {
        match self {
            Self::Immediate { branch, .. } | Self::Admitted { branch, .. } => branch,
        }
    }

    pub fn entry_id(&self) -> Option<&EntryId> {
        match self {
            Self::Immediate { entry_id, .. } => entry_id.as_ref(),
            Self::Admitted { entry_id, .. } => Some(entry_id),
        }
    }
}
