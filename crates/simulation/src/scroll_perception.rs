//! What a reader perceives of canonical, already-applied scroll payloads.
//! None of these facts identify an unknown item or report a numerical bonus.
use crate::abilities::{Outcome, OutcomeStatus, ResolvedEffect};
use crate::content_ids::ConditionId;
use crate::perceived::{Perceived, ReadingEffect};
use crate::rules::Ruleset;
use crate::{ActorId, EquipmentAlteration, Game, GameError};

#[derive(Clone, Copy)]
struct Senses {
    sight: bool,
}
impl Senses {
    fn visual(self, effect: ReadingEffect) -> Option<ReadingEffect> {
        self.sight.then_some(effect)
    }

    fn read_cue(self, rules: &Ruleset, effect: &ResolvedEffect) -> Option<ReadingEffect> {
        // Mapping reports the empty result too: it tells the reader why
        // a consumed scroll did not change the remembered viewport.
        if !effect.changed() && !matches!(effect, ResolvedEffect::MapTopology { .. }) {
            return None;
        }
        match effect {
            ResolvedEffect::AlterEquipment { alteration } => match alteration.plan.alteration {
                EquipmentAlteration::EnchantWeapon => self.visual(ReadingEffect::WeaponGlowed),
                EquipmentAlteration::EnchantArmor => self.visual(ReadingEffect::ArmorGlowed),
                EquipmentAlteration::ProtectArmor => self.visual(ReadingEffect::ArmorSheen),
                EquipmentAlteration::RemoveCurse => Some(ReadingEffect::WeightLifted),
            },
            ResolvedEffect::ApplyCondition { id, .. } if puts_to_sleep(rules, id) => {
                Some(ReadingEffect::Drowsy)
            }
            ResolvedEffect::Relocate { .. } => Some(ReadingEffect::GroundShifted),
            ResolvedEffect::MapTopology { changed: false } => Some(ReadingEffect::NothingMapped),
            ResolvedEffect::MapTopology { changed: true } => Some(ReadingEffect::LevelMapped),
            ResolvedEffect::DetectFood { .. } => Some(ReadingEffect::FoodSensed),
            _ => None,
        }
    }
}

/// Whether the scenario's rules say this condition is sleep.
fn puts_to_sleep(rules: &Ruleset, condition: &ConditionId) -> bool {
    rules
        .condition(condition)
        .is_some_and(|definition| definition.sleeping)
}

impl crate::Actor {
    pub(crate) fn under_sleep_effect(&self, rules: &Ruleset) -> bool {
        self.combat.as_ref().is_some_and(|combat| {
            combat.creature().conditions().instances().any(|entry| {
                entry.phase == crate::conditions::ConditionPhase::Active
                    && entry.remaining != Some(0)
                    && puts_to_sleep(rules, &entry.condition)
            })
        })
    }
}

impl Game {
    /// Applied weapon enchantment is recognizable only by its visual cue.
    /// Other changed effects on the same scroll retain their own evidence.
    pub(crate) fn discerns_read_effect(&self, reader: ActorId, outcome: &Outcome) -> bool {
        outcome.effects.iter().any(|effect| {
            effect.changed()
                && match effect {
                    ResolvedEffect::AlterEquipment { alteration }
                        if alteration.plan.alteration == EquipmentAlteration::EnchantWeapon =>
                    {
                        self.actors[&reader].perception().sight
                    }
                    _ => true,
                }
        })
    }

    pub(crate) fn perceive_read_effects(
        &mut self,
        reader: ActorId,
        outcome: &Outcome,
    ) -> Result<(), GameError> {
        let empty_mapping = outcome.result == OutcomeStatus::Unaffected
            && matches!(
                outcome.effects.as_slice(),
                [ResolvedEffect::MapTopology { changed: false }]
            );
        if outcome.result != OutcomeStatus::Applied && !empty_mapping {
            return Ok(());
        }
        let senses = Senses {
            sight: self
                .actors
                .get(&reader)
                .ok_or(GameError::UnknownActor)?
                .perception()
                .sight,
        };
        let distorted = self.projected_hallucination(reader)?.is_some();
        let mut cues = Vec::new();
        for effect in &outcome.effects {
            let Some(effect) = senses.read_cue(&self.content.rules, effect) else {
                continue;
            };
            if !cues.contains(&effect) {
                cues.push(effect);
                self.perceive(reader, Perceived::Reading { effect, distorted });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rules with one more condition, which is sleep only if `sleeping`.
    fn rules(id: &str, sleeping: bool) -> Ruleset {
        let mut document = crate::test_creatures::ruleset().document().clone();
        document.conditions.push(
            serde_json::from_value(serde_json::json!({
                "id": id, "family": id, "name": "Asleep", "sleeping": sleeping,
                "lifecycle": "timed", "modifiers": [], "stacking": {"kind": "extend"},
                "source_scoped": false, "descriptors": [], "capacity": "reject",
                "timing": {"kind": "actor_active", "on_expiry": {"kind": "remove"}},
                "restrictions": ["voluntary_actions"], "preparation": "pause"
            }))
            .unwrap(),
        );
        (*Ruleset::validate(document).unwrap()).clone()
    }

    #[test]
    fn only_a_condition_the_rules_call_sleep_makes_a_reader_drowsy() {
        let senses = Senses { sight: true };
        for (id, sleeping, cue) in [
            ("fixture.slumber", true, Some(ReadingEffect::Drowsy)),
            // The name alone says nothing: this one merely stops its owner.
            ("rogue.sleep", false, None),
        ] {
            let effect = ResolvedEffect::ApplyCondition {
                id: ConditionId::new(id).unwrap(),
                duration: 100,
            };
            assert_eq!(senses.read_cue(&rules(id, sleeping), &effect), cue, "{id}");
        }
    }

    #[test]
    fn repeated_mapping_reports_no_new_terrain_without_unsuppressing_other_noops() {
        let senses = Senses { sight: true };
        let rules = crate::test_creatures::ruleset();
        assert_eq!(
            senses.read_cue(&rules, &ResolvedEffect::MapTopology { changed: false }),
            Some(ReadingEffect::NothingMapped)
        );
        assert_eq!(
            senses.read_cue(&rules, &ResolvedEffect::DetectFood { changed: false }),
            None
        );
    }

    #[test]
    fn a_blind_reader_feels_effects_but_sees_none() {
        let blind = Senses { sight: false };
        let rules = rules("fixture.slumber", true);
        assert_eq!(blind.visual(ReadingEffect::ArmorGlowed), None);
        let sleepy = ResolvedEffect::ApplyCondition {
            id: ConditionId::new("fixture.slumber").unwrap(),
            duration: 100,
        };
        assert_eq!(blind.read_cue(&rules, &sleepy), Some(ReadingEffect::Drowsy));
        assert_eq!(
            Senses { sight: true }.visual(ReadingEffect::ArmorGlowed),
            Some(ReadingEffect::ArmorGlowed)
        );
        assert_eq!(
            blind.read_cue(&rules, &ResolvedEffect::MapTopology { changed: true }),
            Some(ReadingEffect::LevelMapped)
        );
    }
}
