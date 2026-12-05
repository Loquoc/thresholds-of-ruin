//! Initial conditions for tests that require unknown authored instances.
use crate::{
    journal::{Command, JournalContent, WizardResult},
    Engine,
};
use tor_protocol::ActorId;

/// Use the production wizard recipe rather than mutating inventory/knowledge.
/// This operates before attaching Service connections, without advancing time.
pub(crate) fn grant(engine: &mut Engine, actor: ActorId, recipe: &str, identity: &str) -> u64 {
    let before = engine.observation(actor).unwrap().tick;
    engine.enable_wizard().unwrap();
    let result = engine
        .command(
            "fixture-setup",
            "fixture-setup",
            actor,
            &format!("fixture-grant-{recipe}-{}", actor.0),
            &engine.branch().clone(),
            Command::Wizard {
                display_basis: None,
                expected_boundary: engine.causal_boundary(actor).unwrap(),
                operation: crate::developer::parse_wizard(&format!(
                    "item give self recipe {recipe} identity {identity}"
                ))
                .unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.observation(actor).unwrap().tick, before);
    let JournalContent::Wizard {
        result: WizardResult::ItemGiven {
            actor: recipient,
            item,
        },
        ..
    } = result.entry.content
    else {
        panic!("expected a real authored item grant");
    };
    assert_eq!(recipient, actor);
    item
}
