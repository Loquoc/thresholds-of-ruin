//! Pure effect resolution, with no mutable Game access.
use super::{
    AbilityPlan, AttemptedParticipation, CheckPhase, CheckSide, CheckThreshold, FrozenRider,
    FrozenStrike, PlannedAmount, PlannedCheck, PlannedEffect, UnselectedReason,
};
use crate::content_ids::{AbilityId, ConditionId, DescriptorId};
use crate::dice::{roll_check, Edge, CHECK_EDGE_CAPACITY};
use crate::public_plan::PublicPlanObservation;
use crate::resolution_diagnostics::{ResolutionObserver, ResolutionStep, TraceField, TraceValue};
use crate::resources::Resource;
pub use crate::rules::EffectRecipient;
use crate::rules::{CheckActor, Selector};
use crate::ActorId;
use serde::{Deserialize, Serialize};
use tor_world::Shared;

/// Bounded live facts captured once for a primary or rider payload. The selected
/// target remains the check/descriptor-protection subject; source is used only
/// when that payload applies its effects to the source actor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolutionContext {
    pub hold_damage: Option<HoldDamageExecution>,
    pub observation: Option<Shared<PublicPlanObservation>>,
    pub source: Option<ApplicationSnapshot>,
    pub spatial: Option<super::SpatialInput>,
    pub relocation: Option<RelocationInput>,
    pub target_recovery_context: Option<crate::health_recovery::RecoveryContext>,
    pub source_recovery_context: Option<crate::health_recovery::RecoveryContext>,
    /// The target is on another plane and the strike cannot harm it there:
    /// its damage is skipped. The strike still lands and spends its time.
    pub intangible: bool,
}
/// Current whole-body-valid endpoints, never a frozen hidden target or path.
/// The resolver samples only after delivery selects the relocation payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelocationInput {
    pub from: super::Placement,
    pub destinations: Vec<super::Placement>,
    pub mode: super::MovementMode,
}
/// The sole dynamic relationship operand. Every attack statistic stays frozen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldDamageExecution {
    pub id: crate::linked_hold::HoldId,
    pub bonus: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplicationSnapshot {
    pub creature: crate::creatures::CreatureState,
    pub observed_plan: Option<Shared<PublicPlanObservation>>,
}
/// The same actor-local mutation kernel is used for pure preview and publication.
pub(crate) struct ActorEffectState<'a> {
    pub creature: &'a mut crate::creatures::CreatureState,
    pub observed_plan: Option<&'a mut Option<Shared<PublicPlanObservation>>>,
    pub placement: Option<&'a mut super::Placement>,
    pub recovery_context: Option<crate::health_recovery::RecoveryContext>,
}

/// Ordinary condition rejection is a soft payload result. Creature rebuild or
/// limit failures are hard errors and must reject the enclosing transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectApplicationError {
    InvalidDefinition,
    RandomnessExhausted,
    Condition(crate::conditions::ConditionError),
    Creature(crate::creatures::CreatureStateError),
}
impl From<crate::conditions::ConditionError> for EffectApplicationError {
    fn from(error: crate::conditions::ConditionError) -> Self {
        Self::Condition(error)
    }
}
impl From<crate::creatures::CreatureStateError> for EffectApplicationError {
    fn from(error: crate::creatures::CreatureStateError) -> Self {
        Self::Creature(error)
    }
}
impl From<EffectApplicationError> for crate::GameError {
    fn from(error: EffectApplicationError) -> Self {
        match error {
            EffectApplicationError::InvalidDefinition => {
                Self::Rule(super::RuleError::InvalidDefinition)
            }
            EffectApplicationError::RandomnessExhausted => {
                Self::Rule(super::RuleError::InvalidPlan)
            }
            EffectApplicationError::Creature(error) => Self::Creature(error),
            EffectApplicationError::Condition(error) => Self::Rule(match error {
                crate::conditions::ConditionError::Capacity => super::RuleError::ConditionCapacity,
                _ => super::RuleError::InvalidDefinition,
            }),
        }
    }
}

/// Borrowed resolver input. Environmental checks share the ordinary kernel but
/// never acquire an ability identity, actor-owned source statistics or costs.
#[derive(Clone, Copy, Debug)]
pub enum ResolutionPlan<'a> {
    Ability(&'a AbilityPlan),
    Strike {
        ability: &'a AbilityPlan,
        strike: &'a FrozenStrike,
    },
    Rider {
        ability: &'a AbilityPlan,
        rider: &'a FrozenRider,
        ordinal: u16,
    },
    ProjectileEncounter {
        projectile: &'a super::ProjectilePlan,
        target: ActorId,
        check: &'a PlannedCheck,
        effect_edge: i64,
    },
    RayEncounter {
        ray: &'a super::RayPlan,
        target: ActorId,
        check: &'a PlannedCheck,
    },
    Effects {
        actor: ActorId,
        target: ActorId,
        effects: &'a [PlannedEffect],
    },
    Exposure {
        actor: ActorId,
        target: ActorId,
        effects: &'a [PlannedEffect],
        descriptors: &'a [DescriptorId],
    },
    Environment {
        target: ActorId,
        check: &'a PlannedCheck,
        effects: &'a [PlannedEffect],
        descriptors: &'a [DescriptorId],
    },
}
impl<'a> From<&'a AbilityPlan> for ResolutionPlan<'a> {
    fn from(plan: &'a AbilityPlan) -> Self {
        Self::Ability(plan)
    }
}
/// Common borrowed operands of the two resolver inputs; never persisted.
struct ResolutionInput<'a> {
    actor: ActorId,
    target: ActorId,
    ability: Option<&'a AbilityId>,
    check: Option<&'a PlannedCheck>,
    on_success: &'a [PlannedEffect],
    on_failure: &'a [PlannedEffect],
    descriptors: &'a [DescriptorId],
    shared_owner: Option<CheckSide>,
}
impl<'a> ResolutionPlan<'a> {
    pub(crate) fn spatial_effect(self) -> Option<&'a PlannedEffect> {
        let input = self.input();
        input
            .on_success
            .iter()
            .chain(input.on_failure)
            .find(|effect| effect.spatial())
    }

    pub(crate) fn source_effects(self) -> bool {
        let input = self.input();
        input
            .on_success
            .iter()
            .chain(input.on_failure)
            .any(|effect| effect.recipient() == EffectRecipient::Source)
    }
    pub(crate) fn observes_public_plan(self) -> bool {
        let input = self.input();
        input
            .on_success
            .iter()
            .chain(input.on_failure)
            .any(|effect| matches!(effect, PlannedEffect::ObservePublicPlan))
    }
    pub(crate) fn contextual_conditions(
        self,
        role: EffectRecipient,
        rules: &crate::rules::Ruleset,
    ) -> bool {
        let input = self.input();
        input
            .on_success
            .iter()
            .chain(input.on_failure)
            .any(|effect| {
                if effect.recipient() != role {
                    return false;
                }
                if let PlannedEffect::ApplyPersistentCondition {
                    cancels: Some(id), ..
                } = effect
                {
                    if rules.condition(id).is_some_and(|condition| {
                        rules.modifiers_use_recovery_context(&condition.modifiers)
                    }) {
                        return true;
                    }
                }
                let id = match effect {
                    PlannedEffect::ApplyCondition { id, .. }
                    | PlannedEffect::ApplyPersistentCondition { id, .. }
                    | PlannedEffect::ApplyConditionForTurns { id, .. }
                    | PlannedEffect::RemoveCondition { id }
                    | PlannedEffect::ApplyQualifiedConditionToSource { id, .. } => id,
                    _ => return false,
                };
                rules.condition(id).is_some_and(|condition| {
                    rules.modifiers_use_recovery_context(&condition.modifiers)
                })
            })
    }
    fn input(self) -> ResolutionInput<'a> {
        match self {
            Self::Ability(plan) => Self::Strike {
                ability: plan,
                strike: &plan.strikes[0],
            }
            .input(),
            Self::Strike { ability, strike } => ResolutionInput {
                actor: ability.actor,
                target: ability.target,
                ability: Some(&ability.ability),
                check: strike.check.as_ref(),
                on_success: &strike.on_success,
                on_failure: &strike.on_failure,
                descriptors: &strike.descriptors,
                shared_owner: match strike.shared_check {
                    Some(CheckPhase::Primary { side }) => Some(side),
                    _ => None,
                },
            },
            Self::Rider { ability, rider, .. } => ResolutionInput {
                actor: ability.actor,
                target: ability.target,
                // A rider is part of its strike, not another public ability event.
                ability: None,
                check: rider.check.as_ref(),
                on_success: &rider.effects,
                on_failure: &[],
                descriptors: &rider.descriptors,
                shared_owner: None,
            },
            Self::ProjectileEncounter {
                projectile,
                target,
                check,
                ..
            } => ResolutionInput {
                actor: projectile.actor,
                target,
                ability: Some(&projectile.ability),
                check: Some(check),
                on_success: &projectile.effects,
                on_failure: &[],
                descriptors: &[],
                shared_owner: Some(CheckSide::Initiating),
            },
            Self::RayEncounter { ray, target, check } => ResolutionInput {
                actor: ray.actor,
                target,
                ability: Some(&ray.ability),
                check: Some(check),
                on_success: &[],
                on_failure: &ray.effects,
                descriptors: &ray.descriptors,
                shared_owner: None,
            },
            Self::Effects {
                actor,
                target,
                effects,
            } => ResolutionInput {
                actor,
                target,
                ability: None,
                check: None,
                on_success: effects,
                on_failure: &[],
                descriptors: &[],
                shared_owner: None,
            },
            Self::Exposure {
                actor,
                target,
                effects,
                descriptors,
            } => ResolutionInput {
                actor,
                target,
                ability: None,
                check: None,
                on_success: effects,
                on_failure: &[],
                descriptors,
                shared_owner: None,
            },
            Self::Environment {
                target,
                check,
                effects,
                descriptors,
            } => ResolutionInput {
                // Existing environmental effects use the recipient as their
                // publication owner; this does not fabricate a source creature.
                actor: target,
                target,
                ability: None,
                check: Some(check),
                on_success: effects,
                on_failure: &[],
                descriptors,
                shared_owner: None,
            },
        }
    }
}
impl PlannedAmount {
    pub(crate) fn roll(&self, rng: &mut u64) -> u32 {
        match self {
            Self::Fixed { amount } => *amount,
            Self::Rolled { dice } => dice.roll(rng, Edge::default()).total,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub(super) creature: crate::creatures::CreatureState,
    context: ResolutionContext,
    claimed_check_tokens: Vec<crate::conditions::TokenReservation>,
}
impl Snapshot {
    /// Dynamic primary checks reserve these exact sources for this payload;
    /// secondary resistance cannot reuse them before publication catches up.
    pub(crate) fn with_claimed_check_tokens(
        mut self,
        tokens: &[crate::conditions::TokenReservation],
    ) -> Self {
        self.claimed_check_tokens = tokens.to_vec();
        self
    }
    pub fn capture(creature: &crate::creatures::CreatureState) -> Self {
        Self {
            creature: creature.clone(),
            context: ResolutionContext::default(),
            claimed_check_tokens: vec![],
        }
    }
    pub fn with_context(mut self, context: ResolutionContext) -> Self {
        self.context = context;
        self
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeStatus {
    Applied,
    Unaffected,
    Miss,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ResolvedEffect {
    Theft {
        quantity: u64,
        relocation: Option<super::Placement>,
    },
    AlterEquipment {
        alteration: crate::ResolvedEquipmentAlteration,
    },
    CorrodeArmor {
        slot: crate::EquipmentSlot,
        amount: u32,
    },
    ApplyLinkedHold {
        policy: crate::linked_hold::HoldPolicy,
    },
    Translate {
        mode: super::MovementMode,
        result: super::MovementResult,
    },
    Relocate {
        mode: super::MovementMode,
        result: super::MovementResult,
    },
    RoomLight {
        changed: bool,
    },
    DetectMonsters {
        id: ConditionId,
        duration: u64,
        changed: bool,
    },
    DetectFood {
        changed: bool,
    },
    MapTopology {
        changed: bool,
    },
    DetectMagic {
        changed: bool,
    },
    DrainLife {
        changed: bool,
    },
    CancelSpecials {
        changed: bool,
    },
    BalefulPolymorph {
        form: Option<crate::content_ids::BodyFormId>,
        changed: bool,
    },
    GainStrength {
        change: super::StrengthGain,
    },
    RaiseLevel {
        amount: u64,
    },
    HasteDose {
        id: ConditionId,
        rest: ConditionId,
        outcome: super::HasteDoseOutcome,
    },
    DirectHealthLoss {
        amount: u64,
    },
    ArrestDescent,
    Damage {
        amount: u32,
    },
    Heal {
        amount: u32,
    },
    HealAndImproveHitDice {
        amount: u32,
        improvements: Vec<crate::progression::HitDieHealthImprovement>,
        build_epoch: crate::creatures::BuildEpoch,
    },
    Nourish {
        amount: u32,
    },
    LoseAttribute {
        attribute: crate::attributes::Attribute,
        amount: u32,
    },
    RestoreAttribute {
        attribute: crate::attributes::Attribute,
        amount: u32,
    },
    DrainLatestHitDie {
        amount: u32,
    },
    RestoreHitDie {
        amount: u32,
    },
    LoseMaximumHealth {
        amount: u32,
    },
    RestoreMaximumHealth {
        amount: u32,
    },
    ApplyCondition {
        id: ConditionId,
        duration: u64,
    },
    ApplyPersistentCondition {
        id: ConditionId,
    },
    RemoveCondition {
        id: ConditionId,
    },
    Restore {
        resource: Resource,
        amount: u32,
    },
    SearchAdjacentGuises {
        roll: crate::discovery::DiscoveryRoll,
    },
    ObservePublicPlan {
        observation: Shared<PublicPlanObservation>,
    },
    ApplyQualifiedConditionToSource {
        id: ConditionId,
        duration: u64,
        qualification: crate::conditions::TokenQualification,
    },
}
fn read_health_improvements<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<crate::progression::HitDieHealthImprovement>, D::Error> {
    let claims =
        crate::bounded::Bounded::<crate::progression::HitDieHealthImprovement, 2>::deserialize(d)?
            .0;
    let ordered = claims.windows(2).all(|pair| {
        if pair[0].ordinal == pair[1].ordinal {
            let mut following = pair[0].clone();
            following.previous += 1;
            following == pair[1]
        } else {
            pair[0].ordinal < pair[1].ordinal
        }
    });
    if claims.is_empty() || !ordered {
        return Err(serde::de::Error::custom(
            "invalid owned Health improvement prefix",
        ));
    }
    Ok(claims)
}
impl ResolvedEffect {
    pub(crate) fn recipient(&self) -> EffectRecipient {
        match self {
            Self::RoomLight { .. }
            | Self::DetectMonsters { .. }
            | Self::DetectFood { .. }
            | Self::MapTopology { .. }
            | Self::DetectMagic { .. }
            | Self::DrainLife { .. }
            | Self::AlterEquipment { .. }
            | Self::SearchAdjacentGuises { .. }
            | Self::ObservePublicPlan { .. }
            | Self::ApplyQualifiedConditionToSource { .. } => EffectRecipient::Source,
            _ => EffectRecipient::Target,
        }
    }
    /// Whether a canonical applied effect changed its target. Condition effects
    /// reach this point only after the shared kernel observed a state change.
    pub(crate) fn changed(&self) -> bool {
        match self {
            Self::AlterEquipment { alteration } => {
                !alteration.plan.targets.is_empty() || !alteration.plan.carried_targets.is_empty()
            }
            Self::Theft { quantity, .. } => *quantity > 0,
            Self::Translate { result, .. } | Self::Relocate { result, .. } => result.changed(),
            Self::RoomLight { changed }
            | Self::DetectMonsters { changed, .. }
            | Self::DetectFood { changed }
            | Self::MapTopology { changed }
            | Self::DetectMagic { changed }
            | Self::DrainLife { changed }
            | Self::CancelSpecials { changed }
            | Self::BalefulPolymorph { changed, .. } => *changed,
            Self::GainStrength { change } => *change != super::StrengthGain::Unchanged,
            Self::RaiseLevel { amount } => *amount > 0,
            Self::HasteDose { .. } => true,
            Self::DirectHealthLoss { amount } => *amount > 0,
            Self::ArrestDescent => false,
            Self::CorrodeArmor { amount, .. }
            | Self::Damage { amount }
            | Self::Heal { amount }
            | Self::Nourish { amount }
            | Self::LoseAttribute { amount, .. }
            | Self::RestoreAttribute { amount, .. }
            | Self::DrainLatestHitDie { amount }
            | Self::RestoreHitDie { amount }
            | Self::LoseMaximumHealth { amount }
            | Self::RestoreMaximumHealth { amount }
            | Self::Restore { amount, .. } => *amount > 0,
            Self::SearchAdjacentGuises { .. }
            | Self::HealAndImproveHitDice { .. }
            | Self::ApplyLinkedHold { .. }
            | Self::ApplyCondition { .. }
            | Self::ApplyPersistentCondition { .. }
            | Self::RemoveCondition { .. }
            | Self::ObservePublicPlan { .. }
            | Self::ApplyQualifiedConditionToSource { .. } => true,
        }
    }
    /// One actor-state effect kernel, shared by pure resolution and publication.
    /// The input contains resolved amounts; protection and RNG belong to resolve.
    pub(crate) fn apply_to(
        &self,
        state: &mut ActorEffectState<'_>,
        source: ActorId,
    ) -> Result<Option<Self>, EffectApplicationError> {
        let creature = &mut *state.creature;
        if creature.health().dead() {
            return Ok(None);
        }
        let applied = match self {
            Self::Theft { .. } => return Ok(None),
            Self::SearchAdjacentGuises { .. }
            | Self::ApplyLinkedHold { .. }
            | Self::CorrodeArmor { .. }
            | Self::AlterEquipment { .. } => self.clone(),
            Self::RoomLight { .. }
            | Self::DrainLife { .. }
            | Self::DetectMonsters { .. }
            | Self::DetectFood { .. }
            | Self::MapTopology { .. }
            | Self::DetectMagic { .. }
            | Self::BalefulPolymorph { .. } => self.clone(),
            Self::CancelSpecials { .. } => Self::CancelSpecials {
                changed: creature.cancel_specials()?,
            },
            Self::GainStrength { .. } => {
                let change = if let Some(context) = state.recovery_context {
                    creature
                        .with_recovery_context(context, |creature| creature.stage_gain_strength())?
                } else {
                    creature.stage_gain_strength()?
                };
                Self::GainStrength { change }
            }
            Self::RaiseLevel { .. } => Self::RaiseLevel {
                amount: creature.stage_raise_level()?,
            },
            Self::HasteDose { id, rest, outcome } => {
                if !outcome.valid()
                    || !creature
                        .build()
                        .ruleset()
                        .condition(id)
                        .zip(creature.build().ruleset().condition(rest))
                        .is_some_and(|(haste, rest)| {
                            super::haste_dose_conditions_valid(haste, rest)
                        })
                {
                    return Err(crate::conditions::ConditionError::InvalidDuration.into());
                }
                let mut candidate = creature.clone();
                let apply = |creature: &mut crate::creatures::CreatureState| -> Result<(), crate::conditions::ConditionError> {
                    match outcome {
                        super::HasteDoseOutcome::Hasted { duration } => {
                            creature.apply_condition(id, source, *duration)?;
                        }
                        super::HasteDoseOutcome::Overdose { rest: duration } => {
                            creature.remove_condition(id)?;
                            if *duration > 0 { creature.apply_condition(rest, source, *duration)?; }
                        }
                    }
                    Ok(())
                };
                if let Some(context) = state.recovery_context {
                    candidate.with_recovery_context(context, apply)?;
                } else {
                    apply(&mut candidate)?;
                }
                *creature = candidate;
                self.clone()
            }
            Self::DirectHealthLoss { amount } => Self::DirectHealthLoss {
                amount: creature.direct_loss_without_reset(*amount),
            },
            Self::ArrestDescent => {
                if !creature.derived().locomotion.levitating {
                    return Ok(None);
                }
                self.clone()
            }
            Self::Relocate { mode, result } => {
                if let super::MovementResult::Moved { from, to } = result {
                    let Some(placement) = state.placement.as_deref_mut() else {
                        return Ok(None);
                    };
                    if placement != from {
                        return Ok(Some(Self::Relocate {
                            mode: *mode,
                            result: super::MovementResult::Stale,
                        }));
                    }
                    *placement = *to;
                }
                self.clone()
            }
            Self::Translate { mode, result } => {
                if let super::MovementResult::Moved { from, to } = result {
                    let Some(placement) = state.placement.as_deref_mut() else {
                        return Ok(None);
                    };
                    if placement != from {
                        return Ok(Some(Self::Translate {
                            mode: *mode,
                            result: super::MovementResult::Stale,
                        }));
                    }
                    *placement = *to;
                }
                self.clone()
            }
            Self::Damage { amount } => Self::Damage {
                amount: creature.damage_without_reset(*amount).applied,
            },
            Self::HealAndImproveHitDice {
                amount,
                improvements,
                build_epoch,
            } => Self::HealAndImproveHitDice {
                amount: creature.heal_and_improve_hit_dice(*amount, improvements, *build_epoch)?,
                improvements: improvements.clone(),
                build_epoch: *build_epoch,
            },
            Self::Heal { amount } => Self::Heal {
                amount: creature.heal(*amount),
            },
            Self::Nourish { amount } => Self::Nourish {
                amount: creature.nourish(*amount),
            },
            Self::DrainLatestHitDie { amount } | Self::RestoreHitDie { amount } => {
                if *amount > 1 {
                    return Err(crate::creatures::CreatureStateError::Inconsistent.into());
                }
                let restore = matches!(self, Self::RestoreHitDie { .. });
                let applied = if *amount == 0 {
                    0
                } else {
                    match creature.stage_hit_die_effect(restore) {
                        Ok(change) => change.applied,
                        // Admission rejects missing source/root before payment.
                        // Later ineligibility is an ordinary spent, unaffected
                        // payload; it cannot refund or replay a resolved prefix.
                        Err(crate::creatures::CreatureStateError::HitDieRestoration(_)) => 0,
                        Err(error) => return Err(error.into()),
                    }
                };
                if restore {
                    Self::RestoreHitDie { amount: applied }
                } else {
                    Self::DrainLatestHitDie { amount: applied }
                }
            }
            Self::LoseAttribute { .. }
            | Self::RestoreAttribute { .. }
            | Self::LoseMaximumHealth { .. }
            | Self::RestoreMaximumHealth { .. } => {
                let apply = |creature: &mut crate::creatures::CreatureState| match self {
                    Self::LoseAttribute { attribute, amount } => {
                        creature.lose_attribute(*attribute, *amount)
                    }
                    Self::RestoreAttribute { attribute, amount } => {
                        creature.restore_attribute(*attribute, *amount)
                    }
                    Self::LoseMaximumHealth { amount } => creature.lose_maximum_health(*amount),
                    Self::RestoreMaximumHealth { amount } => {
                        creature.restore_maximum_health(*amount)
                    }
                    _ => unreachable!("restorable loss effect"),
                };
                let change = if let Some(context) = state.recovery_context {
                    creature.with_recovery_context(context, apply)?
                } else {
                    apply(creature)?
                };
                match self {
                    Self::LoseAttribute { attribute, .. } => Self::LoseAttribute {
                        attribute: *attribute,
                        amount: change.applied,
                    },
                    Self::RestoreAttribute { attribute, .. } => Self::RestoreAttribute {
                        attribute: *attribute,
                        amount: change.applied,
                    },
                    Self::LoseMaximumHealth { .. } => Self::LoseMaximumHealth {
                        amount: change.applied,
                    },
                    Self::RestoreMaximumHealth { .. } => Self::RestoreMaximumHealth {
                        amount: change.applied,
                    },
                    _ => unreachable!("restorable loss effect"),
                }
            }
            Self::Restore { resource, amount } => Self::Restore {
                resource: *resource,
                amount: creature.restore_resource(*resource, *amount),
            },
            Self::RemoveCondition { id } => {
                let changed = if let Some(context) = state.recovery_context {
                    creature
                        .with_recovery_context(context, |creature| creature.remove_condition(id))?
                } else {
                    creature.remove_condition(id)?
                };
                if !changed {
                    return Ok(None);
                }
                self.clone()
            }
            Self::ApplyPersistentCondition { id } => {
                let before = creature.clone();
                if let Some(sensed) = state.recovery_context {
                    creature.with_recovery_context(sensed, |creature| {
                        creature.apply_persistent_condition(id, source)
                    })?;
                } else {
                    creature.apply_persistent_condition(id, source)?;
                }
                if *creature == before {
                    return Ok(None);
                }
                self.clone()
            }
            Self::ApplyCondition { id, duration } => {
                let before = creature.clone();
                if let Some(sensed) = state.recovery_context {
                    creature.with_recovery_context(sensed, |creature| {
                        creature.apply_condition(id, source, *duration)
                    })?;
                } else {
                    creature.apply_condition(id, source, *duration)?;
                }
                if *creature == before {
                    return Ok(None);
                }
                self.clone()
            }
            Self::ApplyQualifiedConditionToSource {
                id,
                duration,
                qualification,
            } => {
                let before = creature.clone();
                let apply = |creature: &mut crate::creatures::CreatureState| {
                    creature.apply_qualified_condition(
                        id,
                        qualification.opponent,
                        *duration,
                        Some(qualification.clone()),
                    )
                };
                if let Some(sensed) = state.recovery_context {
                    creature.with_recovery_context(sensed, apply)?;
                } else {
                    apply(creature)?;
                }
                if *creature == before {
                    return Ok(None);
                }
                self.clone()
            }
            Self::ObservePublicPlan { observation } => {
                let Some(record) = state.observed_plan.as_deref_mut() else {
                    return Ok(None);
                };
                if record.as_ref() == Some(observation) {
                    return Ok(None);
                }
                *record = Some(observation.clone());
                self.clone()
            }
        };
        Ok(Some(applied))
    }
}
/// Actual check evidence for trusted accounting; never ordinary wire disclosure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedCheck {
    pub actor: CheckActor,
    pub success: bool,
    pub opposed: bool,
}
impl<'de> Deserialize<'de> for ResolvedCheck {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            actor: CheckActor,
            success: bool,
            opposed: bool,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        Ok(Self {
            actor: fields.actor,
            success: fields.success,
            opposed: fields.opposed,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    pub actor: ActorId,
    pub target: ActorId,
    pub ability: Option<AbilityId>,
    pub intention: Option<crate::IntentionId>,
    pub result: OutcomeStatus,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub check: Option<ResolvedCheck>,
    /// Secondary recipient check; success negates the delivered payload only.
    pub resistance: Option<ResolvedCheck>,
    pub participation: AttemptedParticipation,
    /// Committed target participation from this primary's executed riders only.
    /// Individual payload publication always starts with false.
    pub target_rider_participated: bool,
    pub effects: Vec<ResolvedEffect>,
}
// Keep trace keys and value types visible without repeating field construction.
fn signed(id: &str, value: i64) -> TraceField<'_> {
    TraceField {
        id,
        value: TraceValue::Signed(value),
    }
}
fn unsigned(id: &str, value: u64) -> TraceField<'_> {
    TraceField {
        id,
        value: TraceValue::Unsigned(value),
    }
}
fn boolean(id: &str, value: bool) -> TraceField<'_> {
    TraceField {
        id,
        value: TraceValue::Bool(value),
    }
}
fn text<'a>(id: &'a str, value: &'a str) -> TraceField<'a> {
    TraceField {
        id,
        value: TraceValue::Text(value),
    }
}
fn dice<'a>(id: &'a str, value: &'a [u16]) -> TraceField<'a> {
    TraceField {
        id,
        value: TraceValue::Dice(value),
    }
}
fn edge(balance: i64) -> Edge {
    Edge::from_counts(
        balance.max(0).min(i64::from(u32::MAX)) as u32,
        balance.saturating_neg().max(0).min(i64::from(u32::MAX)) as u32,
    )
}
/// One shared allocation per strike. Check-only sources never enter this value.
pub(super) struct StrikeBudget {
    check_debit: i64,
    owner: Option<CheckPhase>,
    remaining: Edge,
}
impl StrikeBudget {
    pub(super) fn new(strike: &FrozenStrike) -> Self {
        let check_debit = if strike.shared_check.is_some() {
            strike.edge.clamp(
                -i64::from(CHECK_EDGE_CAPACITY),
                i64::from(CHECK_EDGE_CAPACITY),
            )
        } else {
            0
        };
        Self {
            check_debit,
            owner: strike.shared_check,
            remaining: edge(strike.edge - check_debit),
        }
    }
    pub(super) fn projectile(effect_edge: i64) -> Self {
        let debit = effect_edge.clamp(
            -i64::from(CHECK_EDGE_CAPACITY),
            i64::from(CHECK_EDGE_CAPACITY),
        );
        Self {
            check_debit: debit,
            owner: Some(CheckPhase::Primary {
                side: CheckSide::Initiating,
            }),
            remaining: edge(effect_edge - debit),
        }
    }
    pub(super) fn ray(ray: &super::RayPlan) -> Self {
        let super::contact_policy::RayResolution::Opposed { effect_edge, .. } = &ray.resolution
        else {
            return Self::effects();
        };
        let debit = (*effect_edge).clamp(
            -i64::from(CHECK_EDGE_CAPACITY),
            i64::from(CHECK_EDGE_CAPACITY),
        );
        Self {
            check_debit: debit,
            owner: None,
            remaining: edge(*effect_edge - debit),
        }
    }
    pub(super) fn effects() -> Self {
        Self {
            check_debit: 0,
            owner: None,
            remaining: Edge::default(),
        }
    }
}
/// One frozen launch operand is sampled once per release, before any recipient.
pub(super) fn resolve_ray_launch(
    ray: &super::RayPlan,
    rng: &mut u64,
    observer: &mut dyn ResolutionObserver,
) -> i64 {
    let super::contact_policy::RayResolution::Opposed {
        source_edge,
        source_bonus,
        ..
    } = &ray.resolution
    else {
        unreachable!("only opposed policy invokes launch resolution");
    };
    let mut remaining = edge(*source_edge);
    let allocated = remaining.take(CHECK_EDGE_CAPACITY);
    let before = *rng;
    let rolled = roll_check(rng, allocated);
    let total = i64::from(rolled.kept) + *source_bonus;
    observer.record(ResolutionStep {
        id: "ray_launch_check",
        fields: &[
            dice("rolled", rolled.rolled()),
            dice("retained", rolled.retained()),
            signed("bonus", *source_bonus),
            signed("input_edge", *source_edge),
            signed("edge", allocated.balance()),
            signed("total", total),
            unsigned("rng_before", before),
            unsigned("rng_after", *rng),
        ],
    });
    total
}
/// Resolve a generic opposed check through the same kernel as ordinary abilities.
pub(crate) fn resolve_escape_check(check: &PlannedCheck, rng: &mut u64) -> bool {
    resolve_planned_check(check, rng, None, &StrikeBudget::effects(), &mut ())
}
fn resolve_planned_check(
    check: &PlannedCheck,
    rng: &mut u64,
    shared_owner: Option<CheckSide>,
    budget: &StrikeBudget,
    observer: &mut dyn ResolutionObserver,
) -> bool {
    let mut check_edge = edge(check.edge);
    let allocated = check_edge.take(CHECK_EDGE_CAPACITY);
    let rng_before = *rng;
    let rolled = roll_check(rng, allocated);
    let total = i64::from(rolled.kept) + check.bonus;
    let threshold = match check.threshold {
        CheckThreshold::Fixed { value } => value,
        CheckThreshold::Opposed {
            bonus,
            edge: opposed_edge,
        } => {
            let rng_before = *rng;
            let mut opposed_remaining = edge(opposed_edge);
            let opposed_allocated = opposed_remaining.take(CHECK_EDGE_CAPACITY);
            let opposed = roll_check(rng, opposed_allocated);
            let total = i64::from(opposed.kept) + bonus;
            observer.record(ResolutionStep {
                id: "opposed_check",
                fields: &[
                    dice("rolled", opposed.rolled()),
                    dice("retained", opposed.retained()),
                    unsigned("kept", u64::from(opposed.kept)),
                    signed("input_edge", opposed_edge),
                    signed(
                        "shared_edge_spent",
                        if shared_owner == Some(CheckSide::Opposing) {
                            budget.check_debit
                        } else {
                            0
                        },
                    ),
                    signed("edge", opposed_allocated.balance()),
                    signed("unused_edge", opposed_remaining.balance()),
                    signed("bonus", bonus),
                    signed("total", total),
                    unsigned("rng_before", rng_before),
                    unsigned("rng_after", *rng),
                ],
            });
            total
        }
    };
    observer.record(ResolutionStep {
        id: "check",
        fields: &[
            dice("rolled", rolled.rolled()),
            dice("retained", rolled.retained()),
            unsigned("kept", u64::from(rolled.kept)),
            signed("input_edge", check.edge),
            signed("edge", allocated.balance()),
            signed("unused_edge", check_edge.balance()),
            signed(
                "shared_edge_spent",
                if shared_owner == Some(CheckSide::Initiating) {
                    budget.check_debit
                } else {
                    0
                },
            ),
            signed("shared_damage_edge", budget.remaining.balance()),
            unsigned("rng_before", rng_before),
            unsigned("rng_after", *rng),
            signed("total", total),
            unsigned("roll", u64::from(rolled.kept)),
            signed("bonus", check.bonus),
            signed("threshold", threshold),
            boolean("success", total >= threshold),
        ],
    });
    total >= threshold
}
pub(crate) struct BatchResolution {
    pub resistance_tokens: Vec<crate::conditions::TokenReservation>,
    pub deferred_theft: Option<crate::theft::PlannedTheft>,
    /// A plane shift applies after the batch, like theft.
    pub deferred_plane_shift: Option<PlannedEffect>,
    pub outcome: Outcome,
    /// Ordinary abilities may reject individual condition effects. Authoritative
    /// automatic effects must be able to reject their enclosing transaction.
    pub condition_error: Option<crate::conditions::ConditionError>,
    /// The primary roller's branch; whole-payload immunity selects neither.
    pub selected_branch: Option<crate::rules::RiderTrigger>,
}

/// Select once after resistance succeeds. Geometry is deliberately absent:
/// an unfit draw remains that paid failed draw, never a second selection.
pub(super) fn select_baleful_form(
    creature: &crate::creatures::CreatureState,
    forms: &[crate::content_ids::BodyFormId],
    rng: &mut u64,
) -> Result<Option<crate::content_ids::BodyFormId>, EffectApplicationError> {
    if !crate::rules::valid_body_forms(forms)
        || forms.iter().any(|id| {
            creature
                .build()
                .content()
                .polymorph_body_package(id)
                .is_none()
        })
    {
        return Err(EffectApplicationError::InvalidDefinition);
    }
    let Some(current) = creature.build().active_body_package() else {
        return Ok(None);
    };
    let exact = creature
        .build()
        .content()
        .rules()
        .document()
        .constants
        .polymorph_exact_roster;
    let eligible: Vec<_> = forms
        .iter()
        .filter(|id| exact || **id != current.id)
        .collect();
    if eligible.is_empty() {
        return Ok(None);
    }
    let index = crate::quantity::QuantityRange {
        minimum: 1,
        maximum: eligible.len() as u64,
    }
    .sample(rng)
    .map_err(|_| EffectApplicationError::RandomnessExhausted)?
        - 1;
    Ok(Some(eligible[index as usize].clone()))
}
/// Resolve one payload through the shared pure kernel, preserving the caller's
/// RNG on every hard failure. Ordinary condition rejection remains soft.
pub fn resolve<'a>(
    plan: impl Into<ResolutionPlan<'a>>,
    snapshot: &Snapshot,
    rng: &mut u64,
    observer: &mut impl ResolutionObserver,
) -> Result<Outcome, EffectApplicationError> {
    let mut next_rng = *rng;
    let resolved = resolve_payload(plan.into(), snapshot, &mut next_rng, observer)?;
    *rng = next_rng;
    Ok(resolved.outcome)
}

/// The common resolver with typed condition failure retained for an atomic
/// automatic transaction. Immunity and unchanged Keep applications are Ok(None)
/// in the shared actor kernel, and remain successful no-ops here.
pub(crate) fn resolve_checked<'a>(
    plan: ResolutionPlan<'a>,
    snapshot: &Snapshot,
    rng: &mut u64,
    observer: &mut impl ResolutionObserver,
) -> Result<Outcome, EffectApplicationError> {
    let mut next_rng = *rng;
    let resolved = resolve_payload(plan, snapshot, &mut next_rng, observer)?;
    if let Some(error) = resolved.condition_error {
        return Err(error.into());
    }
    *rng = next_rng;
    Ok(resolved.outcome)
}

/// Runtime-owned receipt retains exact one-shot sources selected by resistance.
/// Pure previews may discard this receipt but authoritative callers must consume it.
pub(crate) fn resolve_receipt<'a>(
    plan: ResolutionPlan<'a>,
    snapshot: &Snapshot,
    rng: &mut u64,
    observer: &mut impl ResolutionObserver,
    strict_conditions: bool,
) -> Result<BatchResolution, EffectApplicationError> {
    let mut next_rng = *rng;
    let resolved = resolve_payload(plan, snapshot, &mut next_rng, observer)?;
    if strict_conditions {
        if let Some(error) = resolved.condition_error {
            return Err(error.into());
        }
    }
    *rng = next_rng;
    Ok(resolved)
}
fn resolve_payload<'a>(
    plan: ResolutionPlan<'a>,
    snapshot: &Snapshot,
    rng: &mut u64,
    observer: &mut impl ResolutionObserver,
) -> Result<BatchResolution, EffectApplicationError> {
    let mut budget = match plan {
        ResolutionPlan::Ability(ability) => StrikeBudget::new(&ability.strikes[0]),
        ResolutionPlan::Strike { strike, .. } => StrikeBudget::new(strike),
        ResolutionPlan::RayEncounter { ray, .. } => StrikeBudget::ray(ray),
        ResolutionPlan::ProjectileEncounter { effect_edge, .. } => {
            StrikeBudget::projectile(effect_edge)
        }
        ResolutionPlan::Rider { .. }
        | ResolutionPlan::Effects { .. }
        | ResolutionPlan::Exposure { .. }
        | ResolutionPlan::Environment { .. } => StrikeBudget::effects(),
    };
    resolve_batch(plan, snapshot, rng, observer, &mut budget)
}

/// The only effect resolver. It reads no game state, writes no actor, and draws only from rng.
pub(super) fn resolve_batch<'a>(
    plan: ResolutionPlan<'a>,
    snapshot: &Snapshot,
    rng: &mut u64,
    observer: &mut impl ResolutionObserver,
    budget: &mut StrikeBudget,
) -> Result<BatchResolution, EffectApplicationError> {
    let ResolutionInput {
        actor,
        target,
        ability,
        check,
        on_success,
        on_failure,
        descriptors,
        mut shared_owner,
    } = plan.input();
    let rules = snapshot.creature.build().ruleset();
    rules
        .validate_payload_recipients(
            descriptors,
            on_success
                .iter()
                .chain(on_failure)
                .map(PlannedEffect::recipient),
        )
        .map_err(|_| EffectApplicationError::InvalidDefinition)?;
    let policy = rules
        .descriptor_resistance(descriptors)
        .map_err(|_| EffectApplicationError::InvalidDefinition)?;
    if let ResolutionPlan::Rider { ordinal, .. } = plan {
        shared_owner =
            (budget.owner == Some(CheckPhase::Rider { ordinal })).then_some(CheckSide::Initiating);
    }
    let mut outcome = Outcome {
        actor,
        target,
        ability: ability.cloned(),
        intention: None,
        result: OutcomeStatus::Unaffected,
        check: None,
        resistance: None,
        participation: AttemptedParticipation::empty(),
        target_rider_participated: false,
        effects: vec![],
    };
    let dead = snapshot.creature.health().dead();
    if dead
        || descriptors.iter().any(|descriptor| {
            snapshot
                .creature
                .derived()
                .protection
                .has_immunity(&Selector::Descriptor {
                    descriptor: descriptor.clone(),
                })
        })
    {
        outcome.participation = if dead {
            AttemptedParticipation::blocked(None, UnselectedReason::Dead)
        } else if check.is_some() {
            AttemptedParticipation::blocked(check, UnselectedReason::Immune)
        } else {
            // With no check, the success payload is already selected. Checked
            // immunity above cannot claim either unresolved branch was attempted.
            AttemptedParticipation::selected(None, on_success)
        };
        observer.record(ResolutionStep {
            id: "effect.immune",
            fields: &[],
        });
        return Ok(BatchResolution {
            resistance_tokens: vec![],
            deferred_theft: None,
            deferred_plane_shift: None,
            outcome,
            condition_error: None,
            selected_branch: None,
        });
    }

    let success = if let Some(check) = check {
        resolve_planned_check(check, rng, shared_owner, budget, observer)
    } else {
        true
    };
    outcome.check = check.map(|check| ResolvedCheck {
        actor: check.actor,
        success,
        opposed: matches!(check.threshold, CheckThreshold::Opposed { .. })
            || matches!(plan, ResolutionPlan::RayEncounter { .. }),
    });
    let effects = if success { on_success } else { on_failure };
    outcome.participation = AttemptedParticipation::selected(check, effects);
    if effects.is_empty() && !success && check.is_some_and(|check| check.actor == CheckActor::User)
    {
        outcome.result = OutcomeStatus::Miss;
    }
    let recipient = effects
        .first()
        .map_or(EffectRecipient::Target, PlannedEffect::recipient);
    if effects.iter().any(|effect| effect.recipient() != recipient)
        || (effects
            .iter()
            .any(|effect| matches!(effect, PlannedEffect::ObservePublicPlan))
            && snapshot.context.observation.is_none())
    {
        return Ok(BatchResolution {
            resistance_tokens: vec![],
            deferred_theft: None,
            deferred_plane_shift: None,
            outcome,
            condition_error: None,
            selected_branch: None,
        });
    }
    let mut resistance_tokens = vec![];
    if !effects.is_empty() {
        if let Some(policy) = policy {
            let mut captured = crate::hazard_checks::capture_hazard_skill_check(
                &snapshot.creature,
                target,
                policy.skill,
                policy.difficulty,
                &snapshot.claimed_check_tokens,
            )
            .map_err(|_| EffectApplicationError::InvalidDefinition)?;
            captured.check.actor = CheckActor::Target;
            captured.check.target_participates = true;
            let before = *rng;
            let resisted = resolve_planned_check(
                &captured.check,
                rng,
                None,
                &StrikeBudget::effects(),
                observer,
            );
            outcome.resistance = Some(ResolvedCheck {
                actor: CheckActor::Target,
                success: resisted,
                opposed: false,
            });
            resistance_tokens = captured.tokens;
            observer.record(ResolutionStep {
                id: "payload_resistance",
                fields: &[
                    signed("difficulty", i64::from(policy.difficulty)),
                    boolean("success", resisted),
                    unsigned("rng_before", before),
                    unsigned("rng_after", *rng),
                ],
            });
            if resisted {
                return Ok(BatchResolution {
                    resistance_tokens,
                    deferred_theft: None,
                    deferred_plane_shift: None,
                    outcome,
                    condition_error: None,
                    selected_branch: Some(if success {
                        crate::rules::RiderTrigger::Success
                    } else {
                        crate::rules::RiderTrigger::Failure
                    }),
                });
            }
        }
    }
    let mut application = match recipient {
        EffectRecipient::Target => ApplicationSnapshot {
            creature: snapshot.creature.clone(),
            observed_plan: None,
        },
        EffectRecipient::Source => {
            let Some(source) = &snapshot.context.source else {
                return Ok(BatchResolution {
                    resistance_tokens,
                    deferred_theft: None,
                    deferred_plane_shift: None,
                    outcome,
                    condition_error: None,
                    selected_branch: None,
                });
            };
            source.clone()
        }
    };
    let mut placement = snapshot
        .context
        .spatial
        .map(|input| input.placement)
        .or_else(|| snapshot.context.relocation.as_ref().map(|input| input.from));
    let mut condition_error = None;
    let mut deferred_theft = None;
    let mut deferred_plane_shift = None;
    for effect in effects {
        // Once damage kills the target, later effects cannot revive or mutate it.
        if application.creature.health().dead() {
            break;
        }
        if let PlannedEffect::Theft { theft } = effect {
            deferred_theft = Some(theft.clone());
            continue;
        }
        if let PlannedEffect::PlaneShift { .. } = effect {
            deferred_plane_shift = Some(effect.clone());
            continue;
        }
        if snapshot.context.intangible && matches!(effect, PlannedEffect::Damage { .. }) {
            continue;
        }
        let inputs = EffectRollInputs {
            creature: &application.creature,
            snapshot,
            target,
            condition_rejected: condition_error.is_some(),
        };
        let Some(effect) = roll_planned_effect(effect, &inputs, rng, budget, observer)? else {
            continue;
        };
        let nourishment_offered = match effect {
            ResolvedEffect::Nourish { amount } => Some(amount),
            _ => None,
        };
        let effect = match effect.apply_to(
            &mut ActorEffectState {
                creature: &mut application.creature,
                observed_plan: Some(&mut application.observed_plan),
                placement: placement.as_mut(),
                recovery_context: match recipient {
                    EffectRecipient::Target => snapshot.context.target_recovery_context,
                    EffectRecipient::Source => snapshot.context.source_recovery_context,
                },
            },
            actor,
        ) {
            Ok(Some(effect)) => effect,
            Ok(None) => continue,
            Err(
                error @ EffectApplicationError::Condition(
                    crate::conditions::ConditionError::InvalidGeneration,
                ),
            ) => return Err(error),
            Err(EffectApplicationError::Condition(error)) => {
                condition_error.get_or_insert(error);
                if let ResolvedEffect::ApplyCondition { id, .. }
                | ResolvedEffect::ApplyPersistentCondition { id } = &effect
                {
                    observer.record(ResolutionStep {
                        id: "condition.rejected",
                        fields: &[text("condition", id.as_str())],
                    });
                }
                continue;
            }
            Err(
                error @ (EffectApplicationError::Creature(_)
                | EffectApplicationError::InvalidDefinition
                | EffectApplicationError::RandomnessExhausted),
            ) => return Err(error),
        };
        if let (Some(offered), ResolvedEffect::Nourish { amount }) = (nourishment_offered, &effect)
        {
            observer.nourishment(offered, *amount);
        }
        if effect.changed() {
            outcome.result = OutcomeStatus::Applied;
        }
        outcome.effects.push(effect);
    }
    Ok(BatchResolution {
        resistance_tokens,
        deferred_theft,
        deferred_plane_shift,
        outcome,
        condition_error,
        selected_branch: Some(if success {
            crate::rules::RiderTrigger::Success
        } else {
            crate::rules::RiderTrigger::Failure
        }),
    })
}
/// Read-only inputs for rolling one planned effect.
struct EffectRollInputs<'a> {
    /// The recipient as earlier effects in this batch left it.
    creature: &'a crate::creatures::CreatureState,
    snapshot: &'a Snapshot,
    target: ActorId,
    /// An earlier condition in this batch was rejected.
    condition_rejected: bool,
}

/// Roll one planned effect into the exact effect to apply, consuming
/// randomness in plan order. `None` skips the effect. Theft is deferred by the
/// caller and never reaches this function.
fn roll_planned_effect(
    effect: &PlannedEffect,
    inputs: &EffectRollInputs,
    rng: &mut u64,
    budget: &mut StrikeBudget,
    observer: &mut impl ResolutionObserver,
) -> Result<Option<ResolvedEffect>, EffectApplicationError> {
    let resolved = match effect {
        PlannedEffect::Theft { .. } | PlannedEffect::PlaneShift { .. } => return Ok(None),
        PlannedEffect::TeleportRandom | PlannedEffect::TeleportToRayOrigin => {
            let mode = inputs
                .snapshot
                .context
                .relocation
                .as_ref()
                .map_or(super::MovementMode::Forced, |input| input.mode);
            let to = if let Some(input) = inputs.snapshot.context.relocation.as_ref() {
                if matches!(effect, PlannedEffect::TeleportRandom) && !input.destinations.is_empty()
                {
                    // Reuse the bounded unbiased selection used by ring/trap
                    // relocation; a single possible endpoint consumes no draw.
                    let index = crate::quantity::QuantityRange {
                        minimum: 1,
                        maximum: input.destinations.len() as u64,
                    }
                    .sample(rng)
                    .map_err(|_| EffectApplicationError::RandomnessExhausted)?
                        - 1;
                    Some((input.from, input.destinations[index as usize]))
                } else if matches!(effect, PlannedEffect::TeleportToRayOrigin) {
                    match input.destinations.as_slice() {
                        [only] => Some((input.from, *only)),
                        _ => None,
                    }
                } else {
                    None
                }
            } else {
                None
            };
            let result = to.map_or(super::MovementResult::Blocked, |(from, to)| {
                super::MovementResult::Moved { from, to }
            });
            ResolvedEffect::Relocate { mode, result }
        }
        PlannedEffect::RoomLight => ResolvedEffect::RoomLight { changed: false },
        PlannedEffect::DetectMonsters { id, turn_ticks } => ResolvedEffect::DetectMonsters {
            id: id.clone(),
            duration: crate::detection_lifecycle::duration(*turn_ticks)
                .ok_or(crate::conditions::ConditionError::InvalidDuration)?,
            changed: false,
        },
        PlannedEffect::DetectFood => ResolvedEffect::DetectFood { changed: false },
        PlannedEffect::MapTopology => ResolvedEffect::MapTopology { changed: false },
        PlannedEffect::DetectMagic => ResolvedEffect::DetectMagic { changed: false },
        PlannedEffect::DrainLife => ResolvedEffect::DrainLife { changed: false },
        PlannedEffect::CancelSpecials => ResolvedEffect::CancelSpecials { changed: false },
        PlannedEffect::BalefulPolymorph { forms } => ResolvedEffect::BalefulPolymorph {
            form: select_baleful_form(inputs.creature, forms, rng)?,
            changed: false,
        },
        PlannedEffect::GainStrength => ResolvedEffect::GainStrength {
            change: super::StrengthGain::Unchanged,
        },
        PlannedEffect::RaiseLevel => ResolvedEffect::RaiseLevel { amount: 0 },
        PlannedEffect::HasteDose {
            id,
            rest,
            turn_ticks,
        } => {
            if !super::valid_haste_turn_ticks(*turn_ticks) {
                return Err(crate::conditions::ConditionError::InvalidDuration.into());
            }
            let overdose = inputs.creature.conditions().has_active(id);
            let dice = if overdose {
                crate::dice::DicePool::new(1, 8, -1)
            } else {
                crate::dice::DicePool::new(1, 4, 3)
            }
            .expect("fixed Haste dose pool");
            let ticks = u64::from(dice.roll(rng, Edge::default()).total)
                .checked_mul(*turn_ticks)
                .ok_or(crate::conditions::ConditionError::InvalidDuration)?;
            let outcome = if overdose {
                super::HasteDoseOutcome::Overdose { rest: ticks }
            } else {
                super::HasteDoseOutcome::Hasted { duration: ticks }
            };
            ResolvedEffect::HasteDose {
                id: id.clone(),
                rest: rest.clone(),
                outcome,
            }
        }
        PlannedEffect::ArrestDescent => {
            // A rejected extension must not turn a failed paid drink into
            // an emergency brake. Checked item resolution rejects it atomically.
            if inputs.condition_rejected {
                return Ok(None);
            }
            ResolvedEffect::ArrestDescent
        }
        PlannedEffect::StepSelfOneCell | PlannedEffect::PushTargetOneCell { .. } => {
            let mode = if matches!(effect, PlannedEffect::StepSelfOneCell) {
                super::MovementMode::Voluntary
            } else {
                super::MovementMode::Forced
            };
            let result = inputs
                .snapshot
                .context
                .spatial
                .filter(|input| input.mode == mode)
                .map_or(super::MovementResult::Blocked, |input| input.result);
            ResolvedEffect::Translate { mode, result }
        }
        PlannedEffect::AlterEquipment { alteration } => ResolvedEffect::AlterEquipment {
            alteration: crate::ResolvedEquipmentAlteration {
                plan: alteration.clone(),
                hit: alteration.alteration == crate::EquipmentAlteration::EnchantWeapon
                    && !alteration.targets.is_empty()
                    && crate::dice::random_word(rng) & 1 == 0,
            },
        },
        PlannedEffect::CorrodeArmor { slot, amount } => ResolvedEffect::CorrodeArmor {
            slot: slot.clone(),
            amount: *amount,
        },
        PlannedEffect::ApplyLinkedHold { policy } => ResolvedEffect::ApplyLinkedHold {
            policy: policy.clone(),
        },
        PlannedEffect::HoldDamage {
            category,
            descriptor,
        } => {
            let Some(execution) = inputs.snapshot.context.hold_damage else {
                return Ok(None);
            };
            let damage = crate::damage::DamageSpec::new(
                vec![crate::damage::DamageComponent::fixed(
                    *category,
                    descriptor.clone(),
                    execution.bonus,
                )],
                None,
            )
            .map_err(|_| crate::creatures::CreatureStateError::Inconsistent)?;
            let resolved = damage.resolve(
                rng,
                budget.remaining,
                &inputs.creature.derived().protection,
                observer,
            );
            budget.remaining = resolved.unused_edge;
            ResolvedEffect::Damage {
                amount: resolved.total,
            }
        }
        PlannedEffect::Damage { damage } => {
            let resolved = damage.resolve(
                rng,
                budget.remaining,
                &inputs.creature.derived().protection,
                observer,
            );
            budget.remaining = resolved.unused_edge;
            ResolvedEffect::Damage {
                amount: resolved.total,
            }
        }
        PlannedEffect::HealPerHitDie {
            dice,
            bonus,
            overflow,
        } => {
            if !super::plan::valid_hit_die_healing(dice, *bonus) {
                return Err(crate::creatures::CreatureStateError::Inconsistent.into());
            }
            let total: i64 = dice
                .iter()
                .map(|pool| i64::from(pool.roll(rng, Edge::default()).total))
                .sum();
            let amount = (total + i64::from(*bonus)).max(0) as u32;
            let excess = u64::from(amount).saturating_sub(inputs.creature.health().injury());
            let count = match overflow {
                crate::rules::HealingOverflow::None => 0,
                crate::rules::HealingOverflow::ImproveEarliestHitDie => usize::from(excess > 0),
                crate::rules::HealingOverflow::ImproveEarliestHitDiceByExcess => {
                    let hit_dice: u64 = dice.iter().map(|pool| u64::from(pool.count())).sum();
                    usize::from(excess > 0) + usize::from(excess > hit_dice + 1)
                }
            };
            let improvements: Vec<_> = inputs
                .creature
                .derived()
                .next_health_improvements
                .iter()
                .take(count)
                .cloned()
                .collect();
            if !improvements.is_empty() {
                ResolvedEffect::HealAndImproveHitDice {
                    amount,
                    improvements,
                    build_epoch: inputs.creature.build_epoch(),
                }
            } else {
                ResolvedEffect::Heal { amount }
            }
        }
        PlannedEffect::Heal { amount } => ResolvedEffect::Heal {
            amount: amount.roll(rng),
        },
        PlannedEffect::Nourish { amount } => ResolvedEffect::Nourish {
            amount: amount.roll(rng),
        },
        PlannedEffect::LoseAttribute { attribute, amount } => ResolvedEffect::LoseAttribute {
            attribute: *attribute,
            amount: amount.roll(rng),
        },
        PlannedEffect::RestoreAttribute { attribute, amount } => ResolvedEffect::RestoreAttribute {
            attribute: *attribute,
            amount: amount.roll(rng),
        },
        PlannedEffect::DrainLatestHitDie => ResolvedEffect::DrainLatestHitDie { amount: 1 },
        PlannedEffect::RestoreHitDie => ResolvedEffect::RestoreHitDie { amount: 1 },
        PlannedEffect::LoseMaximumHealth { amount } => ResolvedEffect::LoseMaximumHealth {
            amount: amount.roll(rng),
        },
        PlannedEffect::RestoreMaximumHealth { amount } => ResolvedEffect::RestoreMaximumHealth {
            amount: amount.roll(rng),
        },
        PlannedEffect::ApplyConditionForTurns {
            id,
            duration,
            turn_ticks,
        } => {
            // Check the entire pool before consuming RNG, not only the sampled value.
            if !duration.valid_turn_duration(*turn_ticks) {
                return Err(crate::conditions::ConditionError::InvalidDuration.into());
            }
            let duration = u64::from(duration.roll(rng))
                .checked_mul(*turn_ticks)
                .filter(|ticks| (1..=crate::limits::NUMERIC as u64).contains(ticks))
                .ok_or(crate::conditions::ConditionError::InvalidDuration)?;
            ResolvedEffect::ApplyCondition {
                id: id.clone(),
                duration,
            }
        }
        PlannedEffect::ApplyPersistentCondition { id, cancels } => {
            // Delivery has selected this payload. Cancellation is ordinary
            // removal, so immunity to establishing `id` does not block it.
            // The establishment branch retains its normal immunity check.
            if let Some(opposite) = cancels
                .as_ref()
                .filter(|opposite| inputs.creature.conditions().has_active(opposite))
            {
                ResolvedEffect::RemoveCondition {
                    id: opposite.clone(),
                }
            } else {
                ResolvedEffect::ApplyPersistentCondition { id: id.clone() }
            }
        }
        PlannedEffect::RemoveCondition { id } => ResolvedEffect::RemoveCondition { id: id.clone() },
        PlannedEffect::ApplyCondition { id, duration } => ResolvedEffect::ApplyCondition {
            id: id.clone(),
            duration: *duration,
        },
        PlannedEffect::Restore { resource, amount } => ResolvedEffect::Restore {
            resource: *resource,
            amount: amount.roll(rng),
        },
        PlannedEffect::SearchAdjacentGuises { check } => ResolvedEffect::SearchAdjacentGuises {
            roll: check.sample(rng),
        },
        PlannedEffect::ObservePublicPlan => ResolvedEffect::ObservePublicPlan {
            observation: inputs
                .snapshot
                .context
                .observation
                .clone()
                .expect("authorized observation payload"),
        },
        PlannedEffect::ApplyQualifiedConditionToSource {
            id,
            duration,
            ability_tag,
        } => ResolvedEffect::ApplyQualifiedConditionToSource {
            id: id.clone(),
            duration: *duration,
            qualification: crate::conditions::TokenQualification {
                opponent: inputs.target,
                ability_tag: ability_tag.clone(),
            },
        },
    };
    Ok(Some(resolved))
}
impl<'de> Deserialize<'de> for ResolvedEffect {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Fields {
            Theft {
                quantity: u64,
                #[serde(deserialize_with = "crate::bounded::required_option")]
                relocation: Option<super::Placement>,
            },
            AlterEquipment {
                alteration: crate::ResolvedEquipmentAlteration,
            },
            CorrodeArmor {
                slot: crate::EquipmentSlot,
                #[serde(deserialize_with = "crate::armor::read_corrosion_amount")]
                amount: u32,
            },
            ApplyLinkedHold {
                policy: crate::linked_hold::HoldPolicy,
            },
            Translate {
                mode: super::MovementMode,
                result: super::MovementResult,
            },
            Relocate {
                mode: super::MovementMode,
                result: super::MovementResult,
            },
            RoomLight {
                changed: bool,
            },
            DetectMonsters {
                id: ConditionId,
                duration: u64,
                changed: bool,
            },
            DetectFood {
                changed: bool,
            },
            MapTopology {
                changed: bool,
            },
            DetectMagic {
                changed: bool,
            },
            DrainLife {
                changed: bool,
            },
            CancelSpecials {
                changed: bool,
            },
            BalefulPolymorph {
                #[serde(deserialize_with = "crate::bounded::required_option")]
                form: Option<crate::content_ids::BodyFormId>,
                changed: bool,
            },
            GainStrength {
                change: super::StrengthGain,
            },
            RaiseLevel {
                amount: u64,
            },
            HasteDose {
                id: ConditionId,
                rest: ConditionId,
                outcome: super::HasteDoseOutcome,
            },
            DirectHealthLoss {
                amount: u64,
            },
            ArrestDescent {},
            Damage {
                amount: u32,
            },
            Heal {
                amount: u32,
            },
            HealAndImproveHitDice {
                amount: u32,
                #[serde(deserialize_with = "read_health_improvements")]
                improvements: Vec<crate::progression::HitDieHealthImprovement>,
                build_epoch: crate::creatures::BuildEpoch,
            },
            Nourish {
                amount: u32,
            },
            LoseAttribute {
                attribute: crate::attributes::Attribute,
                amount: u32,
            },
            RestoreAttribute {
                attribute: crate::attributes::Attribute,
                amount: u32,
            },
            DrainLatestHitDie {
                amount: u32,
            },
            RestoreHitDie {
                amount: u32,
            },
            LoseMaximumHealth {
                amount: u32,
            },
            RestoreMaximumHealth {
                amount: u32,
            },
            ApplyCondition {
                id: ConditionId,
                duration: u64,
            },
            ApplyPersistentCondition {
                id: ConditionId,
            },
            RemoveCondition {
                id: ConditionId,
            },
            Restore {
                resource: Resource,
                amount: u32,
            },
            SearchAdjacentGuises {
                roll: crate::discovery::DiscoveryRoll,
            },
            ObservePublicPlan {
                observation: Shared<PublicPlanObservation>,
            },
            ApplyQualifiedConditionToSource {
                id: ConditionId,
                duration: u64,
                qualification: crate::conditions::TokenQualification,
            },
        }
        let effect = match crate::bounded::named_map(deserializer)? {
            Fields::Theft {
                quantity,
                relocation,
            } => Self::Theft {
                quantity,
                relocation,
            },
            Fields::AlterEquipment { alteration } => Self::AlterEquipment { alteration },
            Fields::CorrodeArmor { slot, amount } => Self::CorrodeArmor { slot, amount },
            Fields::ApplyLinkedHold { policy } => Self::ApplyLinkedHold { policy },
            Fields::Translate { mode, result } => Self::Translate { mode, result },
            Fields::Relocate { mode, result } => Self::Relocate { mode, result },
            Fields::RoomLight { changed } => Self::RoomLight { changed },
            Fields::DetectMonsters {
                id,
                duration,
                changed,
            } => Self::DetectMonsters {
                id,
                duration,
                changed,
            },
            Fields::DetectFood { changed } => Self::DetectFood { changed },
            Fields::MapTopology { changed } => Self::MapTopology { changed },
            Fields::DetectMagic { changed } => Self::DetectMagic { changed },
            Fields::DrainLife { changed } => Self::DrainLife { changed },
            Fields::CancelSpecials { changed } => Self::CancelSpecials { changed },
            Fields::BalefulPolymorph { form, changed } => {
                if changed && form.is_none() {
                    return Err(serde::de::Error::custom(
                        "changed Polymorph requires a body",
                    ));
                }
                Self::BalefulPolymorph { form, changed }
            }
            Fields::GainStrength { change } => Self::GainStrength { change },
            Fields::RaiseLevel { amount } => Self::RaiseLevel { amount },
            Fields::HasteDose { id, rest, outcome } => Self::HasteDose { id, rest, outcome },
            Fields::DirectHealthLoss { amount } => Self::DirectHealthLoss { amount },
            Fields::ArrestDescent {} => Self::ArrestDescent,
            Fields::Damage { amount } => Self::Damage { amount },
            Fields::Heal { amount } => Self::Heal { amount },
            Fields::HealAndImproveHitDice {
                amount,
                improvements,
                build_epoch,
            } => Self::HealAndImproveHitDice {
                amount,
                improvements,
                build_epoch,
            },
            Fields::Nourish { amount } => Self::Nourish { amount },
            Fields::LoseAttribute { attribute, amount } => {
                Self::LoseAttribute { attribute, amount }
            }
            Fields::RestoreAttribute { attribute, amount } => {
                Self::RestoreAttribute { attribute, amount }
            }
            Fields::DrainLatestHitDie { amount } => Self::DrainLatestHitDie { amount },
            Fields::RestoreHitDie { amount } => Self::RestoreHitDie { amount },
            Fields::LoseMaximumHealth { amount } => Self::LoseMaximumHealth { amount },
            Fields::RestoreMaximumHealth { amount } => Self::RestoreMaximumHealth { amount },
            Fields::ApplyCondition { id, duration } => Self::ApplyCondition { id, duration },
            Fields::ApplyPersistentCondition { id } => Self::ApplyPersistentCondition { id },
            Fields::RemoveCondition { id } => Self::RemoveCondition { id },
            Fields::Restore { resource, amount } => Self::Restore { resource, amount },
            Fields::SearchAdjacentGuises { roll } => Self::SearchAdjacentGuises { roll },
            Fields::ObservePublicPlan { observation } => Self::ObservePublicPlan { observation },
            Fields::ApplyQualifiedConditionToSource {
                id,
                duration,
                qualification,
            } => Self::ApplyQualifiedConditionToSource {
                id,
                duration,
                qualification,
            },
        };
        if matches!(&effect, Self::DetectMonsters { duration, .. } if !crate::detection_lifecycle::valid_resolved_duration(*duration))
        {
            return Err(serde::de::Error::custom(
                "invalid monster detection duration",
            ));
        }
        if matches!(&effect, Self::HasteDose { id, rest, outcome } if id == rest || !outcome.valid())
        {
            return Err(serde::de::Error::custom("invalid Haste dose operands"));
        }
        let valid_amount = match effect {
            Self::SearchAdjacentGuises { roll } => roll.valid(),
            Self::Theft { quantity, .. } => quantity > 0,
            Self::CorrodeArmor { amount, .. } => {
                (1..=crate::limits::NUMERIC as u32).contains(&amount)
            }
            Self::HealAndImproveHitDice { amount, .. } => amount <= crate::limits::NUMERIC as u32,
            Self::DrainLatestHitDie { amount } | Self::RestoreHitDie { amount } => amount <= 1,
            Self::LoseAttribute { amount, .. } | Self::RestoreAttribute { amount, .. } => {
                amount <= u32::from(crate::limits::DERIVED_ATTRIBUTE)
            }
            Self::LoseMaximumHealth { amount } | Self::RestoreMaximumHealth { amount } => {
                amount <= crate::limits::NUMERIC as u32
            }
            _ => true,
        };
        if !valid_amount {
            return Err(serde::de::Error::custom(
                "out-of-bounds restorable loss amount",
            ));
        }
        Ok(effect)
    }
}
impl<'de> Deserialize<'de> for Outcome {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            actor: ActorId,
            target: ActorId,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            ability: Option<AbilityId>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            intention: Option<crate::IntentionId>,
            result: OutcomeStatus,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            check: Option<ResolvedCheck>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            resistance: Option<ResolvedCheck>,
            participation: AttemptedParticipation,
            target_rider_participated: bool,
            effects: crate::bounded::Bounded<ResolvedEffect, { crate::limits::EFFECTS_PER_BRANCH }>,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        let outcome = Self {
            actor: fields.actor,
            target: fields.target,
            ability: fields.ability,
            intention: fields.intention,
            result: fields.result,
            check: fields.check,
            resistance: fields.resistance,
            participation: fields.participation,
            target_rider_participated: fields.target_rider_participated,
            effects: fields.effects.0,
        };
        if !outcome.valid() {
            return Err(serde::de::Error::custom(
                "inconsistent outcome evidence or result",
            ));
        }
        Ok(outcome)
    }
}
