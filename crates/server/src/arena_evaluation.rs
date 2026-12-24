//! Offline arena measurement through the ordinary Engine admission/execution path.
use super::{Engine, Failure, Scenario};
use crate::scenario_package::ArenaControl;
use serde::{Serialize, Serializer};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use tor_protocol::{ActorId, ErrorCode};
use tor_simulation::diagnostics::{work_counts, WorkCounts};
use tor_simulation::{
    abilities::{OutcomeStatus, ResolvedEffect},
    combat::CombatEvent,
    resources::Resource,
    rules::CheckActor,
    ActorId as SimActor,
};

/// Current offline run-report contract, shared by success and CLI failure writers.
pub const FORMAT: &str = "tor-arena-run-v7";

fn decimal<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}
/// Failed autonomous decisions in a row before an encounter ends as a stalemate.
const MAX_CONSECUTIVE_FAILED_DECISIONS: u32 = 8;

fn invalid(message: &str) -> Failure {
    Failure::new(ErrorCode::InvalidAction, message)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ArenaTermination {
    ActionLimit,
    TickLimit,
    Elimination { winner: Option<String> },
    Stalemate,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArenaInput {
    #[serde(serialize_with = "decimal")]
    pub seed: u64,
    pub model_hash: String,
    pub ruleset: String,
    pub ruleset_hash: String,
    pub selected: ActorId,
    pub streaming: Option<crate::Streaming>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArenaResource {
    pub resource: &'static str,
    pub maximum: u32,
    pub balance: u32,
    pub available: u32,
    pub reserved: u32,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArenaState {
    #[serde(serialize_with = "decimal")]
    pub health: u64,
    #[serde(serialize_with = "decimal")]
    pub maximum_health: u64,
    #[serde(serialize_with = "decimal")]
    pub injury: u64,
    pub dead: bool,
    pub resources: Vec<ArenaResource>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ArenaAbility {
    #[serde(serialize_with = "decimal")]
    pub resolutions: u64,
    #[serde(serialize_with = "decimal")]
    pub applications: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ArenaEffect {
    #[serde(serialize_with = "decimal")]
    pub applications: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArenaParticipant {
    pub actor: ActorId,
    pub name: String,
    pub faction: String,
    #[serde(serialize_with = "decimal")]
    pub hit_dice: u64,
    pub initial: ArenaState,
    pub final_state: ArenaState,
    #[serde(serialize_with = "decimal")]
    pub attack_checks: u64,
    #[serde(serialize_with = "decimal")]
    pub hits: u64,
    /// Actual resolved damage, including item and environmental outcomes.
    #[serde(serialize_with = "decimal")]
    pub damage_dealt: u64,
    #[serde(serialize_with = "decimal")]
    pub damage_received: u64,
    /// Applied healing from explicit effects, excluding natural recovery.
    #[serde(serialize_with = "decimal")]
    pub healing_received: u64,
    /// Natural recovery measured by injury conservation, never HP-capacity changes.
    #[serde(serialize_with = "decimal")]
    pub health_recovered: u64,
    pub abilities: BTreeMap<String, ArenaAbility>,
    /// Effects this participant's resolutions applied, by kind; a condition
    /// effect is qualified by its condition, as in `apply_condition:frozen`.
    pub effects: BTreeMap<String, ArenaEffect>,
    /// What this participant's committed autonomous decisions did.
    pub behavior: ArenaBehavior,
}

/// Counts of a participant's committed autonomous decisions, by state and
/// outcome. They describe behavior; no decision reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ArenaBehavior {
    #[serde(serialize_with = "decimal")]
    pub decisions: u64,
    /// Decisions with a licensed threat while not frightened.
    #[serde(serialize_with = "decimal")]
    pub attack_decisions: u64,
    #[serde(serialize_with = "decimal")]
    pub attack_abilities: u64,
    #[serde(serialize_with = "decimal")]
    pub attack_moves: u64,
    #[serde(serialize_with = "decimal")]
    pub attack_waits: u64,
    /// Waits because another creature blocked the pursuit.
    #[serde(serialize_with = "decimal")]
    pub blocked_waits: u64,
    #[serde(serialize_with = "decimal")]
    pub flee_decisions: u64,
    #[serde(serialize_with = "decimal")]
    pub flee_moves: u64,
    /// Decisions that left the Flee state.
    #[serde(serialize_with = "decimal")]
    pub escapes: u64,
    #[serde(serialize_with = "decimal")]
    pub engagements_started: u64,
}
impl ArenaBehavior {
    fn add(&mut self, before: &WorkCounts, after: &WorkCounts) {
        let delta = |pick: fn(&WorkCounts) -> usize| (pick(after) - pick(before)) as u64;
        self.decisions += delta(|c| c.ai_decisions);
        self.attack_decisions += delta(|c| c.ai_attack_decisions);
        self.attack_abilities += delta(|c| c.ai_attack_abilities);
        self.attack_moves += delta(|c| c.ai_attack_moves);
        self.attack_waits += delta(|c| c.ai_attack_waits);
        self.blocked_waits += delta(|c| c.ai_blocked_waits);
        self.flee_decisions += delta(|c| c.ai_flee_decisions);
        self.flee_moves += delta(|c| c.ai_flee_moves);
        self.escapes += delta(|c| c.ai_escapes);
        self.engagements_started += delta(|c| c.ai_engagements_started);
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArenaEvaluation {
    pub format: &'static str,
    pub ruleset: String,
    pub ruleset_hash: String,
    pub input: ArenaInput,
    pub input_hash: String,
    #[serde(serialize_with = "decimal")]
    pub tick: u64,
    #[serde(serialize_with = "decimal")]
    pub actions: u64,
    pub termination: ArenaTermination,
    pub participants: Vec<ArenaParticipant>,
    /// Every committed AI step, when requested; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeline: Option<Vec<ArenaStep>>,
}

/// One AI step: who acted, at what tick, the journal entries it appended and
/// the combat events it produced, in their saved shapes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArenaStep {
    #[serde(serialize_with = "decimal")]
    pub tick: u64,
    pub actor: ActorId,
    pub journal: Vec<serde_json::Value>,
    pub events: Vec<serde_json::Value>,
}

/// Optional observation of a run; options never change its outcome.
#[derive(Clone, Copy, Debug, Default)]
pub struct RunOptions {
    pub timeline: bool,
}

fn participant(engine: &Engine, actor: u64) -> Result<ArenaParticipant, Failure> {
    let view = engine
        .game
        .inspect_creature(SimActor(actor))
        .ok_or_else(|| invalid("Arena evaluation requires loaded creature participants"))?;
    let health = view.creature.health();
    let state = ArenaState {
        health: health.current(),
        maximum_health: health.maximum(),
        injury: health.injury(),
        dead: !engine.game.alive(SimActor(actor)),
        resources: view
            .stats
            .resources
            .iter()
            .map(|value| ArenaResource {
                resource: match value.resource {
                    Resource::Stamina => "stamina",
                    Resource::Focus => "focus",
                    Resource::Mana => "mana",
                },
                maximum: value.maximum,
                balance: value.balance,
                available: value.available,
                reserved: value.reserved,
            })
            .collect(),
    };
    Ok(ArenaParticipant {
        actor: ActorId(actor),
        name: view.identity.name,
        faction: view.identity.faction,
        hit_dice: view.stats.hit_dice.total.get(),
        initial: state.clone(),
        final_state: state,
        attack_checks: 0,
        hits: 0,
        damage_dealt: 0,
        damage_received: 0,
        healing_received: 0,
        health_recovered: 0,
        abilities: BTreeMap::new(),
        effects: BTreeMap::new(),
        behavior: ArenaBehavior::default(),
    })
}

fn record_damage(
    participants: &mut BTreeMap<u64, ArenaParticipant>,
    actor: SimActor,
    target: SimActor,
    attack: bool,
    hit: bool,
    damage: u64,
) -> Result<(), Failure> {
    let source = participants
        .get_mut(&actor.0)
        .ok_or_else(|| invalid("Combat actor is outside arena participants"))?;
    source.attack_checks += u64::from(attack);
    source.hits += u64::from(attack && hit);
    source.damage_dealt += damage;
    let defender = participants
        .get_mut(&target.0)
        .ok_or_else(|| invalid("Combat target is outside arena participants"))?;
    defender.damage_received += damage;
    Ok(())
}

fn record_resolution(
    participants: &mut BTreeMap<u64, ArenaParticipant>,
    outcome: &tor_simulation::abilities::Outcome,
) -> Result<(), Failure> {
    let attack = outcome.ability.is_some()
        && outcome
            .check
            .as_ref()
            .is_some_and(|check| check.actor == CheckActor::User);
    let hit = outcome.check.as_ref().is_some_and(|check| check.success);
    let damage = outcome
        .effects
        .iter()
        .map(|effect| match effect {
            ResolvedEffect::Damage { amount } => u64::from(*amount),
            _ => 0,
        })
        .sum();
    record_damage(
        participants,
        outcome.actor,
        outcome.target,
        attack,
        hit,
        damage,
    )?;
    let healing = outcome
        .effects
        .iter()
        .map(|effect| match effect {
            ResolvedEffect::Heal { amount } => u64::from(*amount),
            _ => 0,
        })
        .sum::<u64>();
    participants
        .get_mut(&outcome.target.0)
        .expect("validated participant")
        .healing_received += healing;
    if let Some(ability) = &outcome.ability {
        let counter = participants
            .get_mut(&outcome.actor.0)
            .expect("validated participant")
            .abilities
            .entry(ability.as_str().to_owned())
            .or_default();
        counter.resolutions += 1;
        counter.applications += u64::from(outcome.result == OutcomeStatus::Applied);
    }
    let source = participants
        .get_mut(&outcome.actor.0)
        .expect("validated participant");
    for effect in &outcome.effects {
        source
            .effects
            .entry(effect_name(effect)?)
            .or_default()
            .applications += 1;
    }
    Ok(())
}

/// An effect's report name: its serialized kind, qualified by the condition a
/// condition effect applies.
fn effect_name(effect: &ResolvedEffect) -> Result<String, Failure> {
    let kind = serde_json::to_value(effect)
        .ok()
        .and_then(|value| value["kind"].as_str().map(str::to_owned))
        .ok_or_else(|| invalid("Arena effect has no kind"))?;
    Ok(match effect {
        ResolvedEffect::ApplyCondition { id, .. }
        | ResolvedEffect::ApplyPersistentCondition { id } => format!("{kind}:{}", id.as_str()),
        _ => kind,
    })
}
fn measured_recovery(value: &ArenaParticipant) -> Result<u64, Failure> {
    value
        .initial
        .injury
        .checked_add(value.damage_received)
        .and_then(|injury| injury.checked_sub(value.healing_received))
        .and_then(|injury| injury.checked_sub(value.final_state.injury))
        .ok_or_else(|| invalid("Arena Health accounting does not conserve injury"))
}

/// Run a fresh, unpaused, all-AI package arena. Errors remain explicit failures;
/// no work is synthesized when the ordinary engine has no admissible decision.
pub fn run(scenario: Scenario) -> Result<ArenaEvaluation, Failure> {
    run_with(scenario, RunOptions::default())
}

/// [`run`] with optional observation such as a per-step timeline.
pub fn run_with(scenario: Scenario, options: RunOptions) -> Result<ArenaEvaluation, Failure> {
    let package = scenario
        .package
        .as_ref()
        .ok_or_else(|| invalid("Arena evaluation requires a scenario package"))?;
    let arena = package
        .manifest
        .arena
        .as_ref()
        .ok_or_else(|| invalid("Scenario is not an arena"))?;
    if arena.control != ArenaControl::AllAi || arena.start_paused {
        return Err(invalid("Arena evaluation requires unpaused all-AI control"));
    }
    let ids = arena.participants.clone();
    let input = ArenaInput {
        seed: scenario.seed,
        model_hash: package.certificate.model_hash.clone(),
        ruleset: package.certificate.ruleset.clone(),
        ruleset_hash: package.certificate.ruleset_hash.clone(),
        selected: ActorId(package.selected),
        streaming: scenario.streaming,
    };
    let bytes = serde_json::to_vec(&input).map_err(|_| invalid("Invalid arena inputs"))?;
    let input_hash = tor_protocol::lower_hex(&Sha256::digest(bytes));
    let mut engine = Engine::memory(scenario)?;
    let mut consecutive_failures = 0_u32;
    let mut participants = ids
        .into_iter()
        .map(|id| Ok((id, participant(&engine, id)?)))
        .collect::<Result<BTreeMap<_, _>, Failure>>()?;
    let mut timeline = options.timeline.then(Vec::new);
    loop {
        let run = engine
            .game
            .arena_run()
            .ok_or_else(|| invalid("Missing arena runtime"))?;
        if run.stop().is_some() {
            break;
        }
        let previous = run.actions;
        let Some((actor, _)) = engine.next_ai_action() else {
            break;
        };
        let journaled = engine.archive.records.len();
        let counts = work_counts();
        engine.advance_ai(actor)?;
        if let Some(value) = participants.get_mut(&actor.0) {
            value.behavior.add(&counts, &work_counts());
        }
        if let Some(timeline) = &mut timeline {
            let saved = |value: Result<serde_json::Value, _>| {
                value.map_err(|_| invalid("Arena timeline entry is not serializable"))
            };
            timeline.push(ArenaStep {
                tick: engine.game.tick(),
                actor: ActorId(actor.0),
                journal: engine.archive.records[journaled..]
                    .iter()
                    .map(|record| saved(serde_json::to_value(&record.entry.content)))
                    .collect::<Result<_, _>>()?,
                events: engine
                    .game
                    .combat_events()
                    .iter()
                    .map(|event| saved(serde_json::to_value(event)))
                    .collect::<Result<_, _>>()?,
            });
        }
        let run = engine.game.arena_run().expect("validated arena runtime");
        let failed = matches!(
            engine
                .archive
                .records
                .last()
                .map(|record| &record.entry.content),
            Some(crate::journal::JournalContent::IntentionFailed { .. })
        );
        if run.actions == previous && failed {
            // An admitted autonomous intention can fail at execution when an
            // opponent's resolution intervenes, such as a hold that resolves
            // first. The actor loses that turn; a long run of such failures
            // ends the encounter as a stalemate instead of looping.
            consecutive_failures += 1;
            if consecutive_failures > MAX_CONSECUTIVE_FAILED_DECISIONS {
                break;
            }
        } else if run.actions != previous + 1 {
            return Err(invalid("Arena decision did not commit exactly one action"));
        } else {
            consecutive_failures = 0;
        }
        for event in engine.game.combat_events() {
            match event {
                CombatEvent::Resolved { outcome, .. } => {
                    record_resolution(&mut participants, outcome)?;
                }
                CombatEvent::Effect { .. }
                | CombatEvent::SequenceEnded { .. }
                | CombatEvent::EscapeResolved { .. }
                | CombatEvent::RespecCompleted { .. }
                | CombatEvent::ItemCurseBlocked { .. }
                | CombatEvent::ItemCompleted { .. }
                | CombatEvent::ItemRefused { .. }
                | CombatEvent::Interrupted { .. }
                | CombatEvent::Died { .. } => {}
            }
        }
    }
    let run = engine.game.arena_run().expect("validated arena runtime");
    let termination = match run.stop() {
        Some(tor_simulation::arena::ArenaStop::ActionLimit) => ArenaTermination::ActionLimit,
        Some(tor_simulation::arena::ArenaStop::TickLimit) => ArenaTermination::TickLimit,
        Some(tor_simulation::arena::ArenaStop::Elimination { winner }) => {
            ArenaTermination::Elimination {
                winner: winner.clone(),
            }
        }
        None => ArenaTermination::Stalemate,
    };
    for (id, value) in &mut participants {
        value.final_state = participant(&engine, *id)?.final_state;
        value.health_recovered = measured_recovery(value)?;
    }
    Ok(ArenaEvaluation {
        format: FORMAT,
        ruleset: input.ruleset.clone(),
        ruleset_hash: input.ruleset_hash.clone(),
        input,
        input_hash,
        tick: engine.game.tick(),
        actions: run.actions,
        termination,
        participants: participants.into_values().collect(),
        timeline,
    })
}

#[cfg(test)]
mod recovery_measurement_tests {
    use super::*;
    fn subject(id: u64) -> ArenaParticipant {
        let state = ArenaState {
            health: 12,
            maximum_health: 20,
            injury: 8,
            dead: false,
            resources: vec![],
        };
        ArenaParticipant {
            actor: ActorId(id),
            name: "subject".into(),
            faction: "neutral".into(),
            hit_dice: 1,
            initial: state.clone(),
            final_state: state,
            attack_checks: 0,
            hits: 0,
            damage_dealt: 0,
            damage_received: 0,
            healing_received: 0,
            health_recovered: 0,
            abilities: BTreeMap::new(),
            effects: BTreeMap::new(),
            behavior: ArenaBehavior::default(),
        }
    }
    #[test]
    fn applied_effects_are_counted_for_their_source_by_kind_and_condition() {
        let mut participants = BTreeMap::from([(1, subject(1)), (2, subject(2))]);
        let frozen = tor_simulation::content_ids::ConditionId::new("frozen").unwrap();
        let outcome = |effects| tor_simulation::abilities::Outcome {
            actor: SimActor(1),
            target: SimActor(2),
            ability: None,
            intention: None,
            result: OutcomeStatus::Applied,
            check: None,
            resistance: None,
            participation: tor_simulation::abilities::AttemptedParticipation::target(),
            target_rider_participated: false,
            effects,
        };
        for effects in [
            vec![
                ResolvedEffect::Damage { amount: 2 },
                ResolvedEffect::ApplyCondition {
                    id: frozen.clone(),
                    duration: 300,
                },
            ],
            vec![
                ResolvedEffect::ApplyCondition {
                    id: frozen,
                    duration: 100,
                },
                ResolvedEffect::Theft {
                    quantity: 3,
                    relocation: None,
                },
            ],
        ] {
            record_resolution(&mut participants, &outcome(effects)).unwrap();
        }
        let counts: BTreeMap<_, _> = participants[&1]
            .effects
            .iter()
            .map(|(name, effect)| (name.as_str(), effect.applications))
            .collect();
        assert_eq!(
            counts,
            BTreeMap::from([("apply_condition:frozen", 2), ("damage", 1), ("theft", 1)])
        );
        assert!(participants[&2].effects.is_empty());
        let report = serde_json::to_value(&participants[&1]).unwrap();
        assert_eq!(
            report["effects"]["apply_condition:frozen"]["applications"],
            "2"
        );
    }
    #[test]
    fn non_ability_damage_and_explicit_healing_conserve_injury_despite_capacity_changes() {
        let mut participants = BTreeMap::from([(1, subject(1)), (2, subject(2))]);
        record_resolution(
            &mut participants,
            &tor_simulation::abilities::Outcome {
                actor: SimActor(1),
                target: SimActor(2),
                ability: None,
                intention: None,
                result: OutcomeStatus::Applied,
                check: None,
                resistance: None,
                participation: tor_simulation::abilities::AttemptedParticipation::target(),
                target_rider_participated: false,
                effects: vec![
                    ResolvedEffect::Damage { amount: 3 },
                    ResolvedEffect::Heal { amount: 2 },
                ],
            },
        )
        .unwrap();
        let source = &participants[&1];
        assert_eq!(
            (source.damage_dealt, source.attack_checks, source.hits),
            (3, 0, 0)
        );
        assert!(source.abilities.is_empty());
        let target = participants.get_mut(&2).unwrap();
        target.final_state = ArenaState {
            health: 193,
            maximum_health: 200,
            injury: 7,
            dead: false,
            resources: vec![],
        };
        assert_eq!((target.damage_received, target.healing_received), (3, 2));
        assert_eq!(measured_recovery(target).unwrap(), 2);
        target.final_state.injury = 10;
        assert!(measured_recovery(target).is_err());
    }
    #[test]
    fn ordered_strikes_arena_counts_only_actual_primary_attacker_checks() {
        for (ability, check, expected) in [
            (Some("basic_melee"), serde_json::Value::Null, (0, 0)),
            (
                Some("basic_melee"),
                serde_json::json!({"actor":"user","success":false,"opposed":false}),
                (1, 0),
            ),
            (
                Some("basic_melee"),
                serde_json::json!({"actor":"user","success":true,"opposed":false}),
                (1, 1),
            ),
            (
                Some("basic_melee"),
                serde_json::json!({"actor":"user","success":true,"opposed":true}),
                (1, 1),
            ),
            (
                Some("basic_melee"),
                serde_json::json!({"actor":"target","success":true,"opposed":false}),
                (0, 0),
            ),
            (
                None,
                serde_json::json!({"actor":"user","success":true,"opposed":false}),
                (0, 0),
            ),
        ] {
            let mut participants = BTreeMap::from([(1, subject(1)), (2, subject(2))]);
            let participation = if check.is_null() {
                "none"
            } else {
                "target_involved"
            };
            let result = if check["actor"] == "user" && check["success"] == false {
                "miss"
            } else {
                "unaffected"
            };
            let outcome = serde_json::from_value(serde_json::json!({
                "actor":1,"target":2,"ability":ability,"intention":null,
                "check":check,"resistance":null,"result":result,"target_rider_participated":false,"effects":[],
                "participation":{"check":participation,"payload":{"kind":"empty"}}
            }))
            .unwrap();
            record_resolution(&mut participants, &outcome).unwrap();
            let source = &participants[&1];
            assert_eq!((source.attack_checks, source.hits), expected);
            assert_eq!(source.abilities.is_empty(), ability.is_none());
        }
    }
}

#[cfg(test)]
#[path = "arena_strike_tests.rs"]
mod strike_denominator_tests;
