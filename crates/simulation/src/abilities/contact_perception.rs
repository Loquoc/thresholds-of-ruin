//! Feedback for committed, felt creature contact.
use super::{EffectRecipient, Outcome, ResolvedEffect};
use crate::attributes::Attribute;
use crate::lifecycle::PublishedResolution;
use crate::perceived::Perceived;
use crate::perception::ActorReferenceKind;
use crate::rules::AbilityDef;
use crate::{Game, GameError};

pub(crate) fn is_natural_bite(definition: &AbilityDef) -> bool {
    definition.is_hostile_natural_melee()
        && definition
            .tags
            .iter()
            .any(|tag| tag.as_str() == "contact_bite")
}

/// Mechanical evidence for the target's felt contact. Only committed primary
/// and rider outcomes are supplied here; disclosure still requires contact.
#[derive(Default)]
pub(super) struct ContactFeedback {
    pub(super) weakened: bool,
    pub(super) resisted: bool,
}

impl ContactFeedback {
    pub(super) fn record(&mut self, outcome: &Outcome) {
        self.weakened |= outcome.effects.iter().any(|effect| {
            effect.recipient() == EffectRecipient::Target
                && matches!(effect, ResolvedEffect::LoseAttribute { attribute: Attribute::Strength, amount } if *amount > 0)
        });
        self.resisted |= outcome
            .resistance
            .is_some_and(|check| check.actor == crate::rules::CheckActor::Target && check.success);
    }
}

impl Game {
    pub(super) fn perceive_felt_bite(
        &mut self,
        primary: PublishedResolution,
        outcome: &Outcome,
        feedback: ContactFeedback,
    ) -> Result<(), GameError> {
        let target = outcome.target;
        let event = self.published_primary_event(primary, outcome)?;
        let by = if self.event_target_source_reference(target, event)
            == Some(ActorReferenceKind::Creature)
        {
            self.actors.get(&target).and_then(|observer| {
                // A creature receipt establishes the reference domain, but
                // doesn't authorize bypassing an apparent identity.
                if crate::hallucination_clock::hallucination_instance(observer).is_some() {
                    return None;
                }
                let source = self.actors.get(&outcome.actor)?;
                let name = crate::observation::projected_actor_name(observer, source);
                crate::perceived::presentable(name).then(|| name.to_owned())
            })
        } else {
            None
        };
        self.perceive(target, Perceived::Bitten { by });
        // The target felt contact and actually resisted a payload. Neither
        // that receipt nor the bite identifies an otherwise unknown effect.
        if feedback.resisted {
            self.perceive(target, Perceived::Resisted);
        }
        if feedback.weakened {
            self.perceive(target, Perceived::Weakened);
        }
        Ok(())
    }
}
