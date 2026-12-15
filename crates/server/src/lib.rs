//! Authoritative sessions, durable action/annotation history, and WebSocket transport.
//!
//! # Ownership and integration
//!
//! - [`Engine`] owns trusted game operations, branch history and accepted receipts.
//!   An accepted operation is not necessarily executed gameplay or durable storage.
//! - [`Service`] owns authenticated attachment/control policy and ordered client
//!   publication. Its constructor reconciles saved work before clients connect.
//! - [`Simulation`] runs the service on one owner thread. [`serve`] provides the
//!   loopback WebSocket transport and graceful shutdown barrier.
//! - [`SavePolicy`] controls background write scheduling and queue admission;
//!   [`SaveStatus`] distinguishes the accepted and durable journal prefixes.
//!
//! Direct engine/tool APIs are trusted backend interfaces, not alternate client
//! authorization paths. Internal journal and simulation values must be projected
//! through the session's disclosure rules before being sent to a frontend.

#[cfg(test)]
#[path = "../../simulation/test_support/checkpoint_json.rs"]
mod checkpoint_fixture;

#[cfg(test)]
#[path = "../../protocol/tests/support/fixture.rs"]
mod fixture;

/// Each commit's read and write sets, for offline measurement.
#[cfg(any(test, feature = "read-sets"))]
pub mod access_log;
mod actions;
mod adapt;
mod advancement_adapter;
mod advancement_page;
#[cfg(test)]
mod advancement_test_support;
pub mod atmosphere;
mod attachments;
mod chart_view;
pub mod creature_authoring;
mod creature_view;
mod developer;
mod diagnostics;
mod engine;
mod entry_ids;
pub mod generation_recipe;
pub mod generator;
mod history_index;
pub mod in_process;
mod map_memory;
mod wizard_position;
pub use map_memory::PreparedMapProjection;
mod outbound;
mod plan_memo;
pub mod procedural_world;
mod wizard_actor;
mod wizard_conditions;
mod wizard_creatures;
mod wizard_items;
mod wizard_resources;
pub use outbound::OutboundLimits;
pub mod journal;
pub mod performance_fixture;
mod preload;
#[doc(hidden)]
pub mod process_diagnostics;
mod public_plan_view;
mod reclaim;
pub use reclaim::use_background_reclaim;
pub mod region_streaming;
mod regions;
mod runner;
mod transfer_journal;
pub use regions::{RegionAcquisitionProfile, Streaming};
pub mod scenario_levels;
pub mod scenario_package;
mod semantic_visual;
mod session;
mod storage;
pub use storage::{inspect_save, SavePolicy, SaveStatus};
mod transport;
pub mod wire_adapter;
pub use engine::{
    ActorSetup, BootstrapProfile, CommandProfile, CommandResult, Engine, Failure,
    PresentationBoundary, RecoveryProfile, RegionCounts, Scenario,
};
pub use runner::{Simulation, SimulationHandle};
#[cfg(feature = "service-contract-host")]
#[doc(hidden)]
pub use session::contract_host::run as run_service_contract_host;
pub use session::{
    Account, RogueReportPage, RogueReportRows, RogueReportSection, RogueReportSummary, Service,
};
pub use transport::serve;

pub use engine::arena_evaluation;

#[cfg(test)]
#[path = "../test_support/packages.rs"]
mod test_packages;

#[cfg(test)]
#[path = "../test_support/unexamined_items.rs"]
mod unexamined_items;

#[cfg(test)]
use crate as host;
#[cfg(test)]
#[path = "../test_support/public_plan.rs"]
mod public_plan_test_fixture;

// Exercise the exact example parser without building a separate test executable.
#[cfg(test)]
#[path = "../example_support/physics_options.rs"]
mod physics_options;

// Exercise the exact offline benchmark inspector and CLI in the ordinary unit target.
#[cfg(test)]
#[path = "../example_support/active_mob_options.rs"]
mod active_mob_options;
#[cfg(test)]
#[path = "../example_support/active_mob_trace.rs"]
mod active_mob_trace;

/// Compare all disclosed fields across separately issued pictures. Identity-only
/// differences are expected; same-picture atomicity tests must use assert_eq!.
#[cfg(test)]
fn assert_disclosed_state_eq(actual: &tor_protocol::StateView, expected: &tor_protocol::StateView) {
    let mut payload = actual.clone();
    payload.snapshot = expected.snapshot.clone();
    payload.revision = expected.revision;
    assert_eq!(&payload, expected);
}

/// Independent spectator oracle: retain every legacy public field and compare
/// exactly, while explicitly replacing the observer-owned item disclosures.
/// Do not use this for same-role equality or reuse the production sanitizer.
#[cfg(test)]
fn assert_spectator_disclosed_state_eq(
    actual: &tor_protocol::StateView,
    owner: &tor_protocol::StateView,
) {
    let mut expected = owner.clone();
    expected.observation.known_item_uses.clear();
    expected.observation.remembered_charge_facts.clear();
    for item in expected.observation.inventory.iter_mut().chain(
        expected
            .observation
            .ground_items
            .iter_mut()
            .map(|row| &mut row.item),
    ) {
        item.identity = "item.unknown".parse().unwrap();
        item.knowledge = tor_protocol::ItemKnowledge::default();
    }
    if let Some(interaction) = &mut expected.observation.interactions {
        interaction.identification = None;
        interaction.curse_blocked.clear();
        for item in &mut interaction.inventory {
            item.charges = None;
            item.known_equipment = None;
            item.known_projectile_bonus = None;
            item.known_cursed = None;
            item.known_protected = None;
        }
    }
    assert_disclosed_state_eq(actual, &expected);
}

#[cfg(feature = "retention-profile")]
#[doc(hidden)]
pub use engine::run_retention_profile;
