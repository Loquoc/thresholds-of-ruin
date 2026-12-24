//! A small lookahead inside the combat stage: weigh attacking now against
//! stepping to a cell where a better attack becomes usable. Each option is
//! valued by the expected damage of the creature's own attacks against the
//! ruleset's base defense, over a short horizon. It never reads the target's
//! real defenses, resistances, health or inventory; it does not recurse,
//! search beyond one route, or draw. See `docs/reference/ai.md#combat-lookahead`.
use super::group_tactics::SidePlan;
use super::{Ai, AiChoice, AttackSelectionMode};
use crate::abilities::{CheckThreshold, Plan, PlannedCheck, PlannedEffect};
use crate::damage::DamageAmount;
use crate::rules::{CheckActor, Reach};
use crate::{Action, ActorId, Game, Observation};
use tor_world::{Direction, Location};

/// The horizon spans this many uses of the attack a step makes usable, plus
/// the steps to get there. The attack usable now is valued over the same time.
const HORIZON_ATTACKS: u128 = 3;
/// Ways to roll one pair of 3d6 checks: the creature's own and an opponent's.
const CHECK_PAIRS: u128 = 216 * 216;
/// Ways to roll each 3d6 total, 3 through 18.
const THREE_D6: [u128; 16] = [1, 3, 6, 10, 15, 21, 25, 27, 27, 25, 21, 15, 10, 6, 3, 1];

/// One use of an attack: its expected damage, in units of one
/// `2 * CHECK_PAIRS`th of a health point, and the ticks it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Estimate {
    damage: u128,
    ticks: u128,
}

impl Estimate {
    /// Whether spending `travel` ticks to reach a cell, then using `then`
    /// over the horizon, deals more than using `self` for the same time.
    /// Ties keep the attack usable now.
    fn worse_than_moving(self, travel: u128, then: Self) -> bool {
        let horizon = travel + HORIZON_ATTACKS * then.ticks;
        HORIZON_ATTACKS * then.damage * self.ticks > self.damage * horizon
    }
}

/// Ways out of 216 that a 3d6 roll reaches `total`.
fn rolls_at_least(total: i64) -> u128 {
    THREE_D6
        .iter()
        .zip(3_i64..)
        .filter(|(_, roll)| *roll >= total)
        .map(|(ways, _)| ways)
        .sum()
}

/// Ways out of `CHECK_PAIRS` that the creature's own check succeeds. A
/// defense the target takes part in is assumed to be the ruleset's base, and
/// an opposed roll is assumed to have no bonus. A check the target rolls is
/// not estimated.
fn success_ways(check: &PlannedCheck, base_defense: i64) -> Option<u128> {
    if check.actor != CheckActor::User {
        return None;
    }
    Some(match check.threshold {
        CheckThreshold::Fixed { value } => {
            let threshold = if check.target_participates {
                base_defense
            } else {
                value
            };
            rolls_at_least(threshold.saturating_sub(check.bonus)) * 216
        }
        CheckThreshold::Opposed { .. } => THREE_D6
            .iter()
            .zip(3_i64..)
            .map(|(ways, opposed)| ways * rolls_at_least(opposed.saturating_sub(check.bonus)))
            .sum(),
    })
}

/// Twice the mean damage of a strike's effects, or `None` when any effect is
/// not damage: the estimate cannot weigh a fright or a theft against damage.
fn doubled_damage(effects: &[PlannedEffect]) -> Option<u128> {
    let mut components = Vec::new();
    for effect in effects {
        let PlannedEffect::Damage { damage } = effect else {
            return None;
        };
        components.extend(damage.components());
    }
    Some(
        components
            .into_iter()
            .map(|component| match component.amount() {
                DamageAmount::Fixed(amount) => 2 * i128::from(amount),
                DamageAmount::Rolled(pool) => {
                    i128::from(pool.count()) * (i128::from(pool.sides()) + 1)
                        + 2 * i128::from(pool.bonus())
                }
            })
            .map(|doubled| u128::try_from(doubled.max(0)).unwrap_or(0))
            .sum(),
    )
}

impl Game {
    /// One use of a planned attack, from the plan's own operands, or `None`
    /// when the plan is not a strike this estimate understands: one with an
    /// effect or rider other than damage is not, so the lookahead never trades
    /// such an attack away or chases one.
    pub(super) fn attack_estimate(&self, actor: ActorId, plan: &Plan) -> Option<Estimate> {
        let ability = plan.as_ability()?;
        let base_defense = i64::from(
            self.creature(actor)?
                .build()
                .ruleset()
                .constants()
                .base_defense,
        );
        let mut damage = 0_u128;
        for strike in &ability.strikes {
            if !strike.riders.is_empty() {
                return None;
            }
            let success = match &strike.check {
                None => CHECK_PAIRS,
                Some(check) => success_ways(check, base_defense)?,
            };
            damage += success * doubled_damage(&strike.on_success)?
                + (CHECK_PAIRS - success) * doubled_damage(&strike.on_failure)?;
        }
        Some(Estimate {
            damage,
            ticks: u128::from(plan.preparation().saturating_add(plan.recovery())).max(1),
        })
    }

    /// In melee, with a step out to a ranged attack on offer: the melee
    /// attack to make instead, when it deals more over the horizon than the
    /// step and the ranged attack. `None` keeps the step.
    pub(super) fn lookahead_melee_instead(
        &self,
        actor: ActorId,
        target: ActorId,
        step: Direction,
        sight: &[tor_world::SightCell],
        view: &Observation,
    ) -> Option<AiChoice> {
        let AiChoice::Frozen(ranged) = self.choose_ai_ability(
            actor,
            target,
            sight,
            view,
            AttackSelectionMode::RepositionProbe,
        )?
        else {
            return None;
        };
        let now =
            self.choose_ai_ability(actor, target, sight, view, AttackSelectionMode::Engage)?;
        let AiChoice::Frozen(melee) = &now else {
            return None;
        };
        let travel = u128::from(self.actors.get(&actor)?.movement_duration(step).ok()?);
        let melee = self.attack_estimate(actor, melee)?;
        let ranged = self.attack_estimate(actor, &ranged)?;
        (!melee.worse_than_moving(travel, ranged)).then_some(now)
    }

    /// Out of melee, with an attack usable now: a step toward the target, when
    /// closing in to its best melee attack deals more over the horizon than
    /// attacking from here. `now` is the attack usable from here.
    pub(super) fn lookahead_close_in(
        &self,
        actor: ActorId,
        ai: &mut Ai,
        target: ActorId,
        now: &AiChoice,
        view: &Observation,
        mut search: Option<&mut crate::travel::RouteSearch<'_>>,
    ) -> Option<AiChoice> {
        let AiChoice::Frozen(plan) = now else {
            return None;
        };
        if !matches!(
            plan.as_ability()?.reach,
            Reach::Sight { .. } | Reach::MutualSight { .. }
        ) {
            return None;
        }
        let at = view
            .visible_actors
            .iter()
            .find(|other| other.id == target)?
            .location;
        let steps = king_distance(view.location, at)?.checked_sub(1)?;
        if steps == 0 {
            return None;
        }
        let now = self.attack_estimate(actor, plan)?;
        let melee = self.melee_estimate(actor, target)?;
        let first = search.as_deref_mut()?.route(at).ok()?.first().copied()?;
        let step = u128::from(
            self.actors
                .get(&actor)?
                .movement_duration(first.direction)
                .ok()?,
        );
        if !now.worse_than_moving(step * u128::from(steps), melee) {
            return None;
        }
        if self.uses_ground(actor) && self.hold_chokepoint(actor, target, view).is_some() {
            return None;
        }
        match self.side_plan(actor, target, view) {
            Some(SidePlan::Take(side)) => {
                return match self.approach_side(actor, ai, view, side, search)? {
                    AiChoice::Request(action) | AiChoice::Tactic(action, _) => Some(
                        AiChoice::Tactic(action, crate::diagnostics::Tactic::CloseIn),
                    ),
                    other => Some(other),
                };
            }
            Some(SidePlan::HoldBack) => return None,
            None => {}
        }
        self.actor_translation(actor, first.direction)?;
        ai.note_visit(view.location);
        Some(AiChoice::Tactic(
            Action::Move(first.direction),
            crate::diagnostics::Tactic::CloseIn,
        ))
    }

    /// The melee attack the creature would choose once adjacent: its first
    /// hostile melee ability, in authored priority order, that it can fund
    /// and compile, estimated as if the target were in reach.
    fn melee_estimate(&self, actor: ActorId, target: ActorId) -> Option<Estimate> {
        let creature = self.creature(actor)?;
        let costs = creature.costs();
        let rules = creature.build().ruleset();
        let mut candidates: Vec<_> = creature
            .derived()
            .abilities
            .iter()
            .filter_map(|id| {
                let definition = rules.ability(id)?;
                (definition.ai.hostile && matches!(definition.reach, Reach::Melee)).then_some((
                    definition.ai.priority,
                    id,
                    definition,
                ))
            })
            .collect();
        candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        candidates.into_iter().find_map(|(_, id, definition)| {
            if let Some(cost) = &definition.cost {
                let available = costs.available(cost.resource);
                let maximum = costs.resources().maximum(cost.resource);
                if !cost
                    .start
                    .checked_add(cost.resolution)
                    .is_some_and(|total| available >= total)
                    || u64::from(available) * 100
                        < u64::from(maximum) * u64::from(definition.ai.minimum_resource_percent)
                {
                    return None;
                }
            }
            let plan = self.compile_estimate_plan(actor, id, target).ok()?;
            self.attack_estimate(actor, &plan)
        })
    }
}

/// King moves between two cells on one region and level.
fn king_distance(from: Location, to: Location) -> Option<u32> {
    (from.region == to.region && from.position.z == to.position.z).then(|| {
        from.position
            .x
            .abs_diff(to.position.x)
            .max(from.position.y.abs_diff(to.position.y))
    })
}

#[cfg(test)]
#[path = "ai_lookahead_tests.rs"]
mod tests;
