//! Disclosed survival facts, current work and time left in an attack.
use tor_client_common::{abilities, ClientState};
use tor_protocol::{
    AbilityAim, Action, DefenseView, HealthRecoveryView, IntentionPhase, ItemWorkKind,
    NutritionView, Observation, PersonalCondition, RestorableLossesView, SequenceView, TravelPhase,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersonalStatus {
    /// Absent for exempt characters and when the owner statistics are unavailable.
    pub nutrition: Option<NutritionView>,
    pub action: Option<PersonalAction>,
    pub health_recovery: Option<HealthRecoveryView>,
    pub restorable_losses: Option<RestorableLossesView>,
    pub defenses: Option<DefenseView>,
    /// Personal effects have actor-active lifetimes, independent of world effects.
    pub conditions: Vec<PersonalCondition>,
    /// Use the latest combat outcome even if the last picture is older.
    pub sequence: Option<SequenceView>,
    /// Permission to stop this attack and step, distinct from cancelling queued work.
    pub can_break_away: bool,
}

// Only the active restraint changes the meaning of a step. A ward
// against the trap can be in this same list.
pub(crate) fn bear_trapped(conditions: &[PersonalCondition]) -> bool {
    conditions.iter().any(|c| {
        c.condition.id == "rogue.bear_trap" && c.phase == tor_protocol::ConditionPhase::Active
    })
}

impl PersonalStatus {
    pub fn bear_trapped(&self) -> bool {
        bear_trapped(&self.conditions)
    }

    /// A protection is not an active condition on the character.
    pub fn active_condition(&self) -> Option<&str> {
        self.conditions
            .iter()
            .find(|condition| condition.phase == tor_protocol::ConditionPhase::Active)
            .map(|condition| condition.condition.name.as_str())
    }

    /// Wait should finish an existing recovery instead of spending a new turn.
    pub fn is_recovering(&self) -> bool {
        matches!(self.action, Some(PersonalAction::Recovering))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PersonalAction {
    /// The character is still recovering, even if the player could queue new work.
    Recovering,
    /// Descriptions name only currently disclosed items, skills and targets.
    Paused(String),
    Preparing(String),
    Suspended,
    Queued,
}

/// Continuing an existing recovery is distinct from spending another turn.
/// The latest ordered status wins even while a picture is catching up.
pub(crate) fn recovering(state: &ClientState) -> bool {
    state.has_control()
        && !state.character_ready()
        && state.intention_for_input().is_none()
        && !state
            .travel()
            .is_some_and(|t| t.phase == TravelPhase::Active)
        && state.outcome_status().is_some_and(|c| {
            !c.dead && !c.terminal && c.preparation_remaining.is_none() && c.recovery_remaining > 0
        })
}

pub(crate) fn status(state: &ClientState) -> PersonalStatus {
    let o = &state.state().observation;
    if state.outcome_status().is_some_and(|c| c.dead || c.terminal) {
        return PersonalStatus::default();
    }
    let stats = o.combat.as_ref().and_then(|c| c.own_stats.as_ref());
    let nutrition = stats
        .map(|stats| stats.nutrition)
        .filter(|n| *n != NutritionView::Exempt);
    let description = |active| {
        o.interactions
            .as_ref()
            .and_then(|i| i.preparation.as_ref())
            .filter(|p| state.observation_current() && p.active == active)
            .map_or_else(|| "action".into(), |work| work_label(o, &work.action))
    };
    let action = if !state.has_control() {
        None
    } else if recovering(state) {
        Some(PersonalAction::Recovering)
    } else {
        match state.intention_for_input().map(|i| i.phase) {
            Some(IntentionPhase::Paused) => Some(PersonalAction::Paused(description(false))),
            Some(IntentionPhase::Started) => Some(PersonalAction::Preparing(description(true))),
            Some(IntentionPhase::Queued) => Some(PersonalAction::Queued),
            Some(IntentionPhase::Suspended) => Some(PersonalAction::Suspended),
            _ => None,
        }
    };
    PersonalStatus {
        nutrition,
        action,
        health_recovery: stats.map(|s| s.health_recovery),
        restorable_losses: stats.map(|s| s.restorable_losses),
        defenses: stats.map(|s| s.defenses),
        conditions: stats.map(|s| s.conditions.clone()).unwrap_or_default(),
        sequence: state.outcome_status().and_then(|s| s.sequence.clone()),
        can_break_away: state.can_cancel_sequence(),
    }
}

fn work_label(o: &Observation, action: &Action) -> String {
    if let Some((kind, item)) = ItemWorkKind::from_action(action) {
        let verb = match kind {
            ItemWorkKind::Equip => "equipping",
            ItemWorkKind::Unequip => "removing",
            ItemWorkKind::Drink => "drinking",
            ItemWorkKind::Eat => "eating",
            ItemWorkKind::Read => "reading",
            ItemWorkKind::Ignite => "lighting",
            ItemWorkKind::Extinguish => "extinguishing",
            ItemWorkKind::Zap => "using",
        };
        return o
            .inventory
            .iter()
            .find(|i| i.id == item)
            .map(|i| i.name.trim())
            .filter(|name| !name.is_empty())
            .map_or_else(|| verb.into(), |name| format!("{verb} the {name}"));
    }
    let visible = |target| {
        o.visible_actors
            .iter()
            .find(|a| a.id == target && a.id != o.self_target)
            .map(|a| a.name.trim())
            .filter(|name| !name.is_empty())
    };
    match action {
        Action::Escape { hold } => o
            .linked_holds
            .iter()
            .find(|h| h.target == *hold)
            .and_then(|h| h.holder)
            .and_then(visible)
            .map_or_else(
                || "escaping a hold".into(),
                |name| format!("escaping {name}’s hold"),
            ),
        Action::UseAbility { id, invocation, .. } => {
            let Some(skill) = abilities::available(o).iter().find(|a| a.id == *id) else {
                return "using a skill".into();
            };
            let mut label = if skill.basic_attack {
                "attack".into()
            } else {
                format!("using {}", skill.name)
            };
            if let AbilityAim::ActorTarget { target } = invocation.aim {
                if let Some(name) = visible(target) {
                    label.push_str(&format!(" on {name}"));
                }
            }
            label
        }
        Action::Respec { .. } => "retraining".into(),
        _ => "action".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_client_common::test_support;
    use tor_protocol::{AbilityInvocation, ItemTarget, SupplySelection};

    #[test]
    fn protection_does_not_raise_a_false_condition_warning() {
        use tor_protocol::{ConditionPhase, ContentRef, EffectAppearance, EffectCue};
        let mut status = PersonalStatus::default();
        let effect = |name: &str, phase| PersonalCondition {
            condition: ContentRef {
                id: name.to_lowercase(),
                name: name.into(),
            },
            phase,
            remaining_ticks: Some(25),
            appearance: EffectAppearance::StatusIndicator,
            cue: EffectCue::Status,
        };
        status
            .conditions
            .push(effect("Chill", ConditionPhase::Protection));
        assert_eq!(status.active_condition(), None);
        status
            .conditions
            .push(effect("Confusion", ConditionPhase::Active));
        assert_eq!(status.active_condition(), Some("Confusion"));
    }

    #[test]
    fn paused_work_does_not_resolve_hidden_names_or_infer_an_attack() {
        let mut o = test_support::observation();
        let target = o.visible_actors[0].id;
        let strike = Action::UseAbility {
            id: "basic_melee".into(),
            invocation: AbilityInvocation {
                aim: AbilityAim::ActorTarget { target },
                weapon: tor_protocol::WeaponSelection::Default,
            },
            supplies: SupplySelection::Carried,
        };
        assert_eq!(work_label(&o, &strike), "attack on sentinel");
        o.visible_actors.clear();
        assert_eq!(work_label(&o, &strike), "attack");
        o.combat.as_mut().unwrap().own_stats = None;
        assert_eq!(work_label(&o, &strike), "using a skill");
        assert_eq!(
            work_label(
                &o,
                &Action::Eat {
                    item: ItemTarget::from_digest([10; 32])
                }
            ),
            "eating"
        );
    }
}
