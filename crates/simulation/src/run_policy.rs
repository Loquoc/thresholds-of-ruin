//! Run-specific policy. The action and damage kernels call these hooks without
//! branching on adventure or arena state.
use crate::{arena::ArenaRun, combat::RunOutcome, ActorId, Game, GameError};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tor_world::ProceduralRegionSpan;

#[path = "rogue_score_inventory.rs"]
pub(crate) mod rogue_score_inventory;
use rogue_score_inventory::{Payout, ScoringInventory};
#[path = "rogue_kills.rs"]
mod rogue_kills;
use rogue_kills::RogueKills;
#[path = "rogue_report.rs"]
mod rogue_report;
pub use rogue_report::{RogueReport, RogueReportItem};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdventureRun {
    /// Decided only by scenario scripts; the engine never ends a run itself.
    pub outcome: RunOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) scoring: Option<RogueAccounting>,
}

/// Internal bookkeeping for a configured single-character Rogue adventure.
/// Neither the raw inventory nor its knowledge flags are part of a player view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RogueAccounting {
    owner: ActorId,
    dungeon: ProceduralRegionSpan,
    pub(crate) phase: RogueAccountingPhase,
    /// None means a reporting bound was exceeded; never present partial counts as exact.
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub(crate) kills: Option<Arc<RogueKills>>,
}

/// The final accounting result is distinct from authored script outcomes:
/// scripts may award victory or defeat, but cannot confirm a player's quit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RogueEnding {
    Victory,
    Defeat,
    Quit,
}

impl From<crate::scripting::RunEnd> for RogueEnding {
    fn from(ending: crate::scripting::RunEnd) -> Self {
        match ending {
            crate::scripting::RunEnd::Victory => Self::Victory,
            crate::scripting::RunEnd::Defeat => Self::Defeat,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum RogueAccountingPhase {
    Playing,
    Fallen {
        inventory: Option<Arc<ScoringInventory>>,
    },
    Finished {
        ending: RogueEnding,
        inventory: Option<Arc<ScoringInventory>>,
        #[serde(deserialize_with = "crate::bounded::required_option")]
        deepest_floor: Option<std::num::NonZeroU32>,
        #[serde(deserialize_with = "crate::bounded::required_option")]
        payout: Option<Payout>,
    },
}

impl Game {
    /// Enable local run accounting during assembly of a single-character
    /// adventure. Package validation decides when this policy is appropriate.
    pub fn configure_rogue_accounting(
        &mut self,
        owner: ActorId,
        dungeon: ProceduralRegionSpan,
    ) -> Result<(), GameError> {
        if self.tick != 0
            || self.combat.selected != Some(owner)
            || self.combat.characters.len() != 1
            || !self.combat.characters.contains(&owner)
        {
            return Err(GameError::Run(RunError::InvalidParticipants));
        }
        let RunMode::Adventure(run) = &mut self.combat.run else {
            return Err(GameError::Run(RunError::InvalidControl));
        };
        if run.scoring.is_some() || run.outcome != RunOutcome::default() {
            return Err(GameError::Run(RunError::AlreadyConfigured));
        }
        run.scoring = Some(RogueAccounting {
            owner,
            dungeon,
            phase: RogueAccountingPhase::Playing,
            kills: Some(Arc::default()),
        });
        Ok(())
    }

    pub(crate) fn rogue_accounting(&self) -> Option<&RogueAccounting> {
        match &self.combat.run {
            RunMode::Adventure(run) => run.scoring.as_ref(),
            RunMode::Arena(_) => None,
        }
    }

    /// Whether this actor owns the adventure’s configured Rogue accounting.
    pub fn has_rogue_accounting(&self, actor: ActorId) -> bool {
        self.rogue_accounting()
            .is_some_and(|scoring| scoring.owner == actor)
    }

    pub(crate) fn captures_rogue_death(&self, actor: ActorId) -> bool {
        self.rogue_accounting().is_some_and(|scoring| {
            scoring.owner == actor && matches!(scoring.phase, RogueAccountingPhase::Playing)
        })
    }

    pub(crate) fn note_rogue_death(&mut self, actor: ActorId, inventory: Option<ScoringInventory>) {
        if !self.captures_rogue_death(actor) {
            return;
        }
        if let RunMode::Adventure(run) = &mut self.combat.run {
            if let Some(scoring) = &mut run.scoring {
                scoring.phase = RogueAccountingPhase::Fallen {
                    inventory: inventory.map(Arc::new),
                };
            }
        }
    }

    pub(crate) fn tracks_rogue_kills(&self, actor: ActorId) -> bool {
        self.rogue_accounting().is_some_and(|scoring| {
            scoring.owner == actor
                && scoring.kills.is_some()
                && !matches!(scoring.phase, RogueAccountingPhase::Finished { .. })
        })
    }

    pub(crate) fn note_rogue_kill(
        &mut self,
        actor: ActorId,
        species: crate::content_ids::SpeciesId,
    ) {
        if !self.tracks_rogue_kills(actor) {
            return;
        }
        let RunMode::Adventure(run) = &mut self.combat.run else {
            return;
        };
        let Some(scoring) = &mut run.scoring else {
            return;
        };
        let Some(kills) = &mut scoring.kills else {
            return;
        };
        if Arc::make_mut(kills).record(species).is_none() {
            scoring.kills = None;
        }
    }

    pub(crate) fn has_confirmed_rogue_quit(&self) -> bool {
        self.rogue_accounting().is_some_and(|score| {
            matches!(
                score.phase,
                RogueAccountingPhase::Finished {
                    ending: RogueEnding::Quit,
                    ..
                }
            )
        })
    }

    /// Apply a previously confirmed quit without advancing the simulation.
    /// The host must separately authorize its controller and persist the
    /// command before publishing the result. Saving is not a call to this.
    pub fn confirm_rogue_quit(&mut self, owner: ActorId) -> Result<(), GameError> {
        let invalid = GameError::Run(RunError::InvalidControl);
        let scoring = self
            .rogue_accounting()
            .filter(|score| score.owner == owner)
            .ok_or(invalid)?;
        if self.run_outcome().terminal {
            return Err(GameError::Run(RunError::Finished));
        }
        if !matches!(scoring.phase, RogueAccountingPhase::Playing)
            || !self.alive(owner)
            || self.is_ai(owner)
            || self.next_actor() != Some(owner)
            || self.pending_intention(owner).is_some()
            || self.preparation(owner).is_some()
        {
            return Err(invalid);
        }
        let settled = self.freeze_rogue_ending(scoring, RogueEnding::Quit);
        let RunMode::Adventure(run) = &mut self.combat.run else {
            return Err(GameError::Run(RunError::InvalidControl));
        };
        let scoring = run.scoring.as_mut().ok_or(invalid)?;
        scoring.phase = settled;
        run.outcome.terminal = true;
        Ok(())
    }

    pub(crate) fn prepare_rogue_ending(
        &self,
        ending: crate::scripting::RunEnd,
        actor: Option<ActorId>,
    ) -> Option<RogueAccountingPhase> {
        let scoring = self.rogue_accounting()?;
        if actor != Some(scoring.owner) || self.run_outcome().terminal {
            return None;
        }
        Some(self.freeze_rogue_ending(scoring, ending.into()))
    }

    fn freeze_rogue_ending(
        &self,
        scoring: &RogueAccounting,
        ending: RogueEnding,
    ) -> RogueAccountingPhase {
        let inventory = match ending {
            RogueEnding::Victory | RogueEnding::Quit if self.alive(scoring.owner) => self
                .capture_scoring_inventory(scoring.owner)
                .ok()
                .map(Arc::new),
            RogueEnding::Defeat => match &scoring.phase {
                RogueAccountingPhase::Fallen { inventory } => inventory.clone(),
                _ => None,
            },
            RogueEnding::Victory | RogueEnding::Quit => None,
        };
        let deepest_floor = self
            .actors
            .get(&scoring.owner)
            .and_then(|owner| owner.visited.range(scoring.dungeon.regions()).next_back())
            .and_then(|&region| scoring.dungeon.floor_at(region))
            .and_then(std::num::NonZeroU32::new);
        let payout = inventory.as_deref().and_then(|input| input.payout(ending));
        RogueAccountingPhase::Finished {
            ending,
            inventory,
            deepest_floor,
            payout,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "state",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum RunMode {
    Adventure(AdventureRun),
    Arena(ArenaRun),
}
impl Default for RunMode {
    fn default() -> Self {
        Self::Adventure(AdventureRun::default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunError {
    NotArena,
    AlreadyConfigured,
    Finished,
    Paused,
    InvalidControl,
    InvalidParticipants,
    InvalidLimits,
    ActionLimit,
}

impl RunMode {
    pub fn outcome(&self) -> RunOutcome {
        match self {
            Self::Adventure(run) => run.outcome.clone(),
            Self::Arena(run) => RunOutcome {
                victor: None,
                deceased: run.deceased,
                terminal: run.stop().is_some(),
            },
        }
    }
    pub fn arena(&self) -> Option<&ArenaRun> {
        match self {
            Self::Adventure(_) => None,
            Self::Arena(run) => Some(run),
        }
    }
    pub fn arena_mut(&mut self) -> Option<&mut ArenaRun> {
        match self {
            Self::Adventure(_) => None,
            Self::Arena(run) => Some(run),
        }
    }
    pub fn execution_enabled(&self) -> bool {
        match self {
            Self::Adventure(run) => !run.outcome.terminal,
            Self::Arena(run) => {
                run.stop().is_none() && (!run.paused() || run.advance_remaining() > 0)
            }
        }
    }
    pub fn deadline(&self) -> Option<u64> {
        match self {
            Self::Adventure(_) => None,
            Self::Arena(run) => run.stop().is_none().then(|| run.deadline()).flatten(),
        }
    }
    pub fn on_death(&mut self, actor: ActorId, selected: Option<ActorId>) {
        if selected != Some(actor) {
            return;
        }
        match self {
            // Death is a fact scripts react to, not a defeat by itself.
            Self::Adventure(run) => run.outcome.deceased = Some(actor),
            Self::Arena(run) => {
                run.deceased = Some(actor);
            }
        }
    }
    pub fn on_action_committed(&mut self) -> Result<(), RunError> {
        match self {
            Self::Adventure(run) => {
                if run.outcome.terminal {
                    Err(RunError::Finished)
                } else {
                    Ok(())
                }
            }
            Self::Arena(run) => run.on_action_committed(),
        }
    }
}

impl Game {
    pub fn run_outcome(&self) -> RunOutcome {
        self.combat.run.outcome()
    }
    pub(crate) fn run_deadline(&self) -> Option<u64> {
        self.combat.run.deadline()
    }
    pub(crate) fn on_action_committed(&mut self) -> Result<(), GameError> {
        self.combat
            .run
            .on_action_committed()
            .map_err(GameError::Run)
    }
    pub(crate) fn on_actor_death(&mut self, actor: ActorId) -> Result<(), GameError> {
        self.combat.run.on_death(actor, self.combat.selected);
        self.check_run_policy()
    }
    pub(crate) fn run_policy_valid(&self) -> bool {
        let outcome = self.run_outcome();
        if !outcome
            .victor
            .is_none_or(|id| self.combat.characters.contains(&id))
            || !outcome
                .deceased
                .is_none_or(|id| self.combat.selected == Some(id) && !self.alive(id))
        {
            return false;
        }
        match &self.combat.run {
            RunMode::Adventure(run) => run.scoring.as_ref().is_none_or(|scoring| {
                self.combat.selected == Some(scoring.owner)
                    && self.combat.characters.len() == 1
                    && self.combat.characters.contains(&scoring.owner)
                    && match &scoring.phase {
                        RogueAccountingPhase::Playing => {
                            !outcome.terminal && outcome.deceased.is_none()
                        }
                        RogueAccountingPhase::Fallen { inventory } => {
                            !outcome.terminal
                                && outcome.deceased == Some(scoring.owner)
                                && inventory.as_ref().is_none_or(|input| input.valid())
                        }
                        RogueAccountingPhase::Finished {
                            ending,
                            inventory,
                            deepest_floor,
                            payout,
                        } => {
                            outcome.terminal
                                && deepest_floor.is_none_or(|value| {
                                    value.get() <= scoring.dungeon.floor_limit()
                                })
                                && (*ending != RogueEnding::Victory
                                    || outcome.victor == Some(scoring.owner))
                                && (*ending != RogueEnding::Quit
                                    || (outcome.deceased.is_none()
                                        && self.alive(scoring.owner)
                                        && self.pending_intention(scoring.owner).is_none()
                                        && self.preparation(scoring.owner).is_none()))
                                && inventory.as_ref().is_none_or(|input| input.valid())
                                && payout.as_ref().is_none_or(|paid| {
                                    inventory
                                        .as_ref()
                                        .is_some_and(|input| input.payout_valid(*ending, paid))
                                })
                        }
                    }
            }),
            RunMode::Arena(_) => self.arena_state_valid(),
        }
    }
    /// Adventures end only through scripts; arenas still stop at their limits.
    pub(crate) fn check_run_policy(&mut self) -> Result<(), GameError> {
        match &self.combat.run {
            RunMode::Adventure(_) => Ok(()),
            RunMode::Arena(_) => self.check_arena_policy(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::ArenaLimits;
    #[test]
    fn selected_death_is_terminal_only_for_adventure_policy() {
        let mut adventure = RunMode::default();
        let mut arena = RunMode::Arena(ArenaRun::new(ArenaLimits::default(), 0).unwrap());
        for policy in [&mut adventure, &mut arena] {
            policy.on_death(ActorId(1), Some(ActorId(1)));
        }
        assert!(!adventure.outcome().terminal, "death alone ends no run");
        assert_eq!(adventure.outcome().deceased, Some(ActorId(1)));
        assert!(!arena.outcome().terminal);
        assert_eq!(arena.outcome().deceased, Some(ActorId(1)));
    }
    #[test]
    fn paused_actions_require_a_step_budget_and_fail_without_mutation() {
        let mut run = ArenaRun::new(ArenaLimits::default(), 0).unwrap();
        run.control(true, 0).unwrap();
        let mut policy = RunMode::Arena(run);
        let before = policy.clone();
        assert_eq!(policy.on_action_committed(), Err(RunError::Paused));
        assert_eq!(policy, before);
        policy.arena_mut().unwrap().control(true, 1).unwrap();
        policy.on_action_committed().unwrap();
        assert_eq!(policy.arena().unwrap().actions, 1);
        assert!(!policy.execution_enabled());
    }
    #[test]
    fn tagged_policy_cannot_decode_a_mismatched_arena_or_adventure_shape() {
        let invalid = serde_json::json!({"kind":"adventure","state":ArenaRun::new(ArenaLimits::default(),0).unwrap()});
        assert!(serde_json::from_value::<RunMode>(invalid).is_err());
    }
    #[test]
    fn legacy_paired_policy_fields_are_rejected() {
        let old = serde_json::json!({
            "run_mode": "arena", "arena": ArenaRun::new(ArenaLimits::default(), 0).unwrap(),
            "objective": null, "outcome": RunOutcome::default()
        });
        assert!(serde_json::from_value::<RunMode>(old).is_err());
        let mut tagged = serde_json::to_value(RunMode::default()).unwrap();
        tagged["arena"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<RunMode>(tagged).is_err());
    }
}

#[cfg(test)]
pub(crate) fn test_dungeon_span() -> ProceduralRegionSpan {
    ProceduralRegionSpan::new(tor_world::RegionId(1), 1, 9).unwrap()
}
