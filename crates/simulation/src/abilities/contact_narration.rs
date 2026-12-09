//! Literal feedback for committed, felt creature contact.
use super::{EffectRecipient, Outcome, ResolvedEffect};
use crate::attributes::Attribute;
use crate::lifecycle::PublishedResolution;
use crate::perception::ActorReferenceKind;
use crate::rules::{AbilityDef, Interaction, Reach, StrikeSource};
use crate::{Game, GameError};

pub(super) fn is_natural_bite(definition: &AbilityDef) -> bool {
    definition.interaction == Interaction::HostileToTarget
        && matches!(definition.reach, Reach::Melee)
        && matches!(definition.strikes, StrikeSource::NaturalMelee { .. })
        && definition
            .tags
            .iter()
            .any(|tag| tag.as_str() == "contact_bite")
}

/// Only effects retained by committed application are supplied here. A
/// resisted or capped payload is absent, regardless of its authored tag.
pub(super) fn committed_target_weakness(outcome: &Outcome) -> bool {
    outcome.effects.iter().any(|effect| {
        effect.recipient() == EffectRecipient::Target
            && matches!(effect, ResolvedEffect::LoseAttribute { attribute: Attribute::Strength, amount } if *amount > 0)
    })
}

impl Game {
    pub(super) fn narrate_felt_bite(
        &mut self,
        primary: PublishedResolution,
        outcome: &Outcome,
        weakened: bool,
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
        if weakened {
            self.narrate_gameplay(target, "You feel weaker.".to_owned());
        }
        Ok(())
    }
}
