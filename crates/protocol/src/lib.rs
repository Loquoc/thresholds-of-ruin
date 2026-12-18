//! Public observation types. Never expose internal world state through this crate.
//!
//! # Integration boundaries
//!
//! [`ClientMessage`] and [`ServerMessage`] describe complete JSON envelopes. Use
//! [`decode_request`] or [`decode_response`] for the shared byte/depth checks;
//! direct Serde decoding is not a substitute for those resource limits.
//!
//! A receiving client keeps one [`ResponseAssembler`] for its ordered connection,
//! including across cancelled reads. Only complete messages may reach its model.
//! Assembly and typed decoding do not authenticate a peer or establish authority:
//! validate disclosed [`StateView`] contents and the connection's stream, branch,
//! sequence and reply context before installing state. [`StateDelta`] additionally
//! requires the exact previous picture, not merely the latest stream cursor.
//!
//! # Independent identities
//!
//! - [`StreamContext`] identifies an attachment and reset generation.
//! - [`StreamCursor`] orders updates; its tick is not a unique message identity.
//! - [`ObservationBase`] identifies the previous picture for delta reconstruction.
//! - [`Readiness`] and [`InputContext`] govern offered input, independently of redraws.
//! - [`RequestReceipt`] identifies accepted work, not a durable save or blanket
//!   evidence that an admitted gameplay action has finished executing.
//!
//! Typed targets and [`SnapshotId`] are opaque references. Their validity depends
//! on the server's disclosure and permission checks, not on a client's ability to
//! construct a syntactically valid value.

#[cfg(test)]
#[path = "../tests/support/fixture.rs"]
mod fixture;

mod atmosphere;
pub use atmosphere::*;
mod attachments;
pub use attachments::*;
mod item_identity;
pub mod livery;
pub use item_identity::{InvalidItemIdentity, ItemIdentity};
mod item_transfer;
pub use item_transfer::*;
mod item_knowledge;
pub use item_knowledge::{
    disclosed_item_name, disclosed_wear, BucStatus, ItemKnowledge, KnownEnchantments,
    KnownItemCondition,
};

mod advancement;
pub use advancement::*;

pub mod chart_pages;

pub mod map_pages;
pub use map_pages::*;

mod strike_inspection;
mod strike_pages;
pub use strike_inspection::*;
pub use strike_pages::*;
mod attack_view;
pub use attack_view::*;

mod bounded;
mod supplies;
pub use supplies::*;
mod codec;
mod combat_diagnostics;
mod combat_trace;
mod projectile_choices;
pub use projectile_choices::*;
mod outcome_facts;
mod user_message;
pub use user_message::*;
mod projectile_selection;
mod public_plan;
pub use combat_diagnostics::*;
pub use combat_trace::*;
pub use outcome_facts::*;
pub use projectile_selection::*;
pub use public_plan::*;
mod creature_catalog;
pub use creature_catalog::*;
mod wizard_report;
pub use wizard_report::*;
mod planes;
pub use planes::*;
mod creature;
mod creature_inspection;
pub use creature::*;
pub use creature_inspection::*;
mod delta;
mod integers;
mod recovery;
pub use recovery::*;
mod targets;
pub use targets::{
    ActorTarget, AppearanceSeed, DoorTarget, HoldTarget, InvalidTarget, ItemTarget, TrapTarget,
};
mod validation;
mod weapon_preview;
pub use weapon_preview::*;
mod effect_presentation;
pub use effect_presentation::*;
mod object_presentation;
pub use object_presentation::*;
mod wire;
pub use codec::*;
pub use delta::*;
use serde::{Deserialize, Serialize};
pub use validation::*;
pub use wire::*;

/// Actor identity is explicit even in single-player sessions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ActorId(#[serde(with = "crate::integers::unsigned")] pub u64);

/// Opaque host-owned attachment identity. It reveals no world topology.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StreamId(pub String);

/// One attachment and its current authoritative snapshot boundary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StreamContext {
    pub stream: StreamId,
    #[serde(with = "crate::integers::unsigned")]
    pub epoch: u64,
}

impl StreamContext {
    pub fn is_valid(&self) -> bool {
        !self.stream.0.is_empty()
            && self.stream.0.len() <= 128
            && !self.stream.0.chars().any(char::is_control)
    }

    /// Prepare a reset without mutating the current context on overflow.
    pub fn next_reset(&self) -> Option<Self> {
        Some(Self {
            stream: self.stream.clone(),
            epoch: self.epoch.checked_add(1)?,
        })
    }
}

/// Exact prior observation within the enclosing stream context and branch.
/// Control, annotation, travel and intention messages do not advance this base.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationBase {
    pub snapshot: SnapshotId,
    pub cursor: StreamCursor,
    #[serde(with = "crate::integers::unsigned")]
    pub revision: u64,
}

/// Position in one actor's disclosed observation stream.
///
/// Sequence numbers are scoped to an attachment, not to the whole simulation.
/// Multiple updates can share a simulation tick. A new snapshot establishes a
/// new stream boundary; old-attachment messages must not enter that stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamCursor {
    #[serde(with = "crate::integers::unsigned")]
    pub sequence: u64,
    #[serde(with = "crate::integers::unsigned")]
    pub tick: u64,
}
