//! Literal feedback for committed, felt creature contact.
use super::{EffectRecipient, Outcome, ResolvedEffect};
use crate::attributes::Attribute;
use crate::lifecycle::PublishedResolution;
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
    pub(super) fn narrate_felt_bite(
        &mut self,
        primary: PublishedResolution,
        outcome: &Outcome,
        feedback: ContactFeedback,
    ) -> Result<(), GameError> {
        let target = outcome.target;
        let event = self.published_primary_event(primary, outcome)?;
        let name = if self.event_target_source_reference(target, event)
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
                (!name.is_empty()).then_some(name)
            })
        } else {
            None
        };
        let bite = name
            .map(|name| format!("The {name} bites you."))
            .filter(|line| {
                line.len() <= crate::scripting::MAX_TEXT_BYTES
                    && !line.chars().any(char::is_control)
            })
            .unwrap_or_else(|| "You feel a sharp bite.".to_owned());
        self.narrate_gameplay(target, bite);
        // The target felt contact and actually resisted a payload. Neither
        // that receipt nor the bite identifies an otherwise unknown effect.
        if feedback.resisted {
            self.narrate_gameplay(target, "You resist an effect of the attack.".to_owned());
        }
        if feedback.weakened {
            self.narrate_gameplay(target, "You feel weaker.".to_owned());
        }
        Ok(())
    }
}
