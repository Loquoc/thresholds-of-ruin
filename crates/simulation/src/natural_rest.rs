//! The private phase clock for natural sleep, independent of magical conditions.
//! The caller supplies elapsed *active* ticks and a dedicated seeded stream.
use crate::{ActorId, Game, GameError};
use serde::{Deserialize, Serialize};
use tor_world::Location;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LairRest {
    pub(crate) anchor: Location,
    pub(crate) room: u32,
    pub(crate) phase: NaturalRest,
    pub(crate) rng: u64,
}

impl LairRest {
    pub(crate) fn new(anchor: Location, room: u32, mut rng: u64) -> Self {
        Self {
            anchor,
            room,
            phase: NaturalRest::on_spawn(&mut rng),
            rng,
        }
    }

    pub(crate) fn valid(self) -> bool {
        self.anchor.region.0 != 0 && self.room > 0 && self.phase.valid()
    }
}

impl Game {
    pub(crate) fn naturally_asleep(&self, id: ActorId) -> bool {
        self.actors.get(&id).is_some_and(|actor| {
            actor.alive() && actor.natural_rest.is_some_and(|rest| rest.phase.sleeping())
        })
    }

    pub(crate) fn ready_lair_rest(&self, id: ActorId) -> Option<LairRest> {
        let actor = self.actors.get(&id)?;
        let rest = actor.natural_rest?;
        let elapsed = self.actor_clock(id).checked_sub(actor.active_since)?;
        let NaturalRest::Awake { remaining } = rest.phase else {
            return None;
        };
        (remaining <= elapsed).then_some(rest)
    }

    pub(crate) fn in_original_lair(&self, at: Location, rest: LairRest) -> bool {
        self.activation_scope_at(rest.anchor.region)
            .and_then(|scope| scope.room_containing(at))
            .is_some_and(|room| room.id == rest.room)
    }

    /// A deliberate idle choice commits on the same staged game as the Wait.
    pub(crate) fn commit_lair_sleep(&mut self, id: ActorId) -> Result<(), GameError> {
        self.settle_actor_time(id)?;
        let actor = self.actors.get(&id).ok_or(GameError::UnknownActor)?;
        if !actor.alive()
            || !self.condition_allows_voluntary_input(id)
            || actor.awareness.alert_at(self.actor_clock(id)).is_some()
            || actor.engagement_at(self.actor_clock(id)).is_some()
            || !self
                .ready_lair_rest(id)
                .is_some_and(|rest| self.in_original_lair(actor.location, rest))
        {
            return Ok(());
        }
        let mut actor = self.actors.get_mut(&id).ok_or(GameError::UnknownActor)?;
        if let Some(rest) = &mut actor.natural_rest {
            let slept = rest.phase.try_sleep_in_lair(&mut rest.rng);
            debug_assert!(slept, "settlement must finish an expired awake interval");
        }
        Ok(())
    }

    pub(crate) fn wake_from_natural_rest(&mut self, id: ActorId) -> Result<bool, GameError> {
        if !self.naturally_asleep(id) {
            return Ok(false);
        }
        self.settle_actor_time(id)?;
        let clock = self.actor_clock(id);
        let mut actor = self.actors.get_mut(&id).ok_or(GameError::UnknownActor)?;
        if !actor.alive() {
            return Ok(false);
        }
        let Some(rest) = actor.natural_rest.as_mut() else {
            return Ok(false);
        };
        if !rest.phase.wake(&mut rest.rng) {
            return Ok(false);
        }
        actor.ready_at = actor.ready_at.max(clock);
        Ok(true)
    }
}

const SLEEP_MIN: u64 = 4_500;
const SLEEP_MAX: u64 = 9_000;
const AWAKE_MIN: u64 = 1_200;
const AWAKE_MAX: u64 = 2_400;

fn sample(rng: &mut u64, minimum: u64, maximum: u64) -> u64 {
    minimum + crate::dice::uniform_below(rng, maximum - minimum + 1)
}

/// Location-independent timing. Returning to the original room and choosing
/// to sleep requires a separate affirmative idle decision, not a timer expiry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "phase", deny_unknown_fields)]
pub(crate) enum NaturalRest {
    Sleeping { remaining: u64 },
    Awake { remaining: u64 },
}

impl NaturalRest {
    pub(crate) fn on_spawn(rng: &mut u64) -> Self {
        Self::Sleeping {
            remaining: sample(rng, SLEEP_MIN, SLEEP_MAX),
        }
    }

    pub(crate) fn sleeping(self) -> bool {
        matches!(self, Self::Sleeping { .. })
    }

    /// Only a sleeper is affected; repeated attacks against an awake creature
    /// do not reroll and extend its minimum awake interval.
    pub(crate) fn wake(&mut self, rng: &mut u64) -> bool {
        if !self.sleeping() {
            return false;
        }
        *self = Self::Awake {
            remaining: sample(rng, AWAKE_MIN, AWAKE_MAX),
        };
        true
    }

    pub(crate) fn next_wake(self) -> Option<u64> {
        match self {
            Self::Sleeping { remaining } => Some(remaining),
            Self::Awake { .. } => None,
        }
    }

    pub(crate) fn advance(&mut self, elapsed: u64, rng: &mut u64) {
        match self {
            Self::Sleeping { remaining } if elapsed < *remaining => {
                *remaining -= elapsed;
            }
            Self::Sleeping { remaining } => {
                let suffix = elapsed - *remaining;
                self.wake(rng);
                self.advance(suffix, rng);
            }
            Self::Awake { remaining } => *remaining = remaining.saturating_sub(elapsed),
        }
    }

    fn ready_to_return(self) -> bool {
        self == Self::Awake { remaining: 0 }
    }

    fn try_sleep_in_lair(&mut self, rng: &mut u64) -> bool {
        if !self.ready_to_return() {
            return false;
        }
        *self = Self::on_spawn(rng);
        true
    }

    pub(crate) fn valid(self) -> bool {
        match self {
            Self::Sleeping { remaining } => (1..=SLEEP_MAX).contains(&remaining),
            Self::Awake { remaining } => remaining <= AWAKE_MAX,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn birth_and_early_wake_sample_each_inclusive_range() {
        let mut sleeps = std::collections::BTreeSet::new();
        let mut intervals = std::collections::BTreeSet::new();
        for seed in 0..65_536 {
            let mut rng = seed;
            let mut rest = NaturalRest::on_spawn(&mut rng);
            sleeps.insert(rest.next_wake().unwrap());
            assert!(rest.wake(&mut rng));
            let NaturalRest::Awake { remaining } = rest else {
                panic!("a natural sleeper must wake immediately");
            };
            intervals.insert(remaining);
            let after = rng;
            assert!(!rest.wake(&mut rng));
            assert_eq!(rng, after);
        }
        assert_eq!(sleeps, (4_500..=9_000).collect());
        assert_eq!(intervals, (1_200..=2_400).collect());
    }

    #[test]
    fn expiry_is_independent_of_settlement_batching() {
        let mut split_rng = 18;
        let mut rest = NaturalRest::on_spawn(&mut split_rng);
        let until_wake = rest.next_wake().unwrap();
        let mut batch_rng = split_rng;
        let mut batch = rest;
        rest.advance(until_wake - 1, &mut split_rng);
        assert_eq!(rest.next_wake(), Some(1));
        rest.advance(1, &mut split_rng);
        assert!(!rest.sleeping());
        rest.advance(137, &mut split_rng);
        batch.advance(until_wake + 137, &mut batch_rng);
        assert_eq!((rest, split_rng), (batch, batch_rng));
        let NaturalRest::Awake { remaining } = rest else {
            unreachable!()
        };
        rest.advance(remaining - 1, &mut split_rng);
        let previous = split_rng;
        assert!(!rest.try_sleep_in_lair(&mut split_rng));
        assert_eq!(split_rng, previous);
        rest.advance(1, &mut split_rng);
        assert!(rest.ready_to_return());
        assert!(rest.try_sleep_in_lair(&mut split_rng));
        assert!((4_500..=9_000).contains(&rest.next_wake().unwrap()));
    }

    #[test]
    fn checkpoint_representation_preserves_partial_intervals() {
        let mut rng = 91;
        let mut rest = NaturalRest::on_spawn(&mut rng);
        rest.advance(18, &mut rng);
        for _ in 0..2 {
            let encoded = serde_json::to_string(&rest).unwrap();
            let restored: NaturalRest = serde_json::from_str(&encoded).unwrap();
            assert!(restored.valid());
            assert_eq!(restored, rest);
            rest.wake(&mut rng);
            rest.advance(27, &mut rng);
        }
        assert!(!(NaturalRest::Sleeping { remaining: 0 }).valid());
        assert!(!(NaturalRest::Awake { remaining: 2_401 }).valid());
    }
}

#[cfg(test)]
mod scheduler_tests {
    use super::*;
    use std::num::NonZeroU64;

    fn sleeper() -> (crate::Game, crate::ActorId, u64) {
        let build = crate::test_creatures::build(crate::test_creatures::species());
        let mut game = crate::Game::two_room_in_stone(42, build.content().clone());
        let position = Location {
            region: tor_world::RegionId(1),
            position: tor_world::Position { x: 1, y: 1, z: 0 },
        };
        let actor = game
            .spawn_actor(position, NonZeroU64::new(100).unwrap())
            .unwrap();
        game.configure_creature(
            actor,
            crate::CreatureIdentity {
                corpse_identity: "item.corpse.test.sleeper".parse().unwrap(),
                name: "sleeper".into(),
                faction: "neutral".into(),
            },
            build,
        )
        .unwrap();
        game.configure_ai(actor, crate::ai::AiProfile::default())
            .unwrap();
        let state = LairRest::new(position, 2, 42);
        let delay = state.phase.next_wake().unwrap();
        game.actors.get_mut(&actor).unwrap().natural_rest = Some(state);
        (game, actor, delay)
    }

    #[test]
    fn lone_sleeper_schedules_exact_expiry_then_gets_an_ordinary_turn() {
        let (mut game, actor, delay) = sleeper();
        assert_eq!(game.next_scheduled_actor(), None);
        assert_eq!(game.next_creature_event_tick(), Some(delay));
        game.advance_to_next_decision().unwrap();
        assert_eq!(game.tick, delay);
        assert_eq!(game.next_scheduled_actor(), Some(actor));
        assert_eq!(game.actors[&actor].ready_at, delay);
        let rest = game.actors[&actor].natural_rest.unwrap();
        assert!(matches!(
            rest.phase,
            NaturalRest::Awake {
                remaining: AWAKE_MIN..=AWAKE_MAX
            }
        ));
    }

    fn born_sleeper() -> (Game, ActorId, ActorId) {
        use crate::floor_activation::{
            DepthBand, DepthInterval, PlacementDecision, PopulationContent, PopulationEntity,
            PopulationPlan, PopulationProfile, PopulationStage, PreparedActorChoice,
            PreparedRoomGroup, PreparedScope, StageResult,
        };
        use crate::prepared_spawn::{DepthGrowth, PreparedActor};
        let build = crate::test_creatures::build(crate::test_creatures::species());
        let mut game = crate::Game::two_room_in_stone(42, build.content().clone());
        let at = |x| Location {
            region: tor_world::RegionId(1),
            position: tor_world::Position { x, y: 1, z: 0 },
        };
        let player = game
            .spawn_actor(at(1), NonZeroU64::new(100).unwrap())
            .unwrap();
        let anchor = at(4);
        game.configure_scenario_policy(Default::default(), Some(player))
            .unwrap();
        game.configure_population(PopulationPlan {
            protagonist: player,
            carried_item_pools: Default::default(),
            profiles: [(
                "baseline".into(),
                PopulationProfile {
                    version: 1,
                    naturally_resting: vec!["sleeper".into()],
                    stages: vec![PopulationStage {
                        id: "birth".into(),
                        version: 1,
                        count: [1, 1],
                        population: PopulationContent::Actors {
                            room_chance: None,
                            avoid_protagonist_sight: false,
                            bands: vec![DepthBand {
                                depth: DepthInterval::Open { minimum: 1 },
                                choices: vec![PreparedActorChoice {
                                    content: "sleeper".into(),
                                    weight: 1,
                                    turn_ticks: 100,
                                    depth_growth: DepthGrowth::Fixed {},
                                    advancement: vec![],
                                    carried_loot: None,
                                    actor: PreparedActor {
                                        build: Some(
                                            crate::creatures::record::BuildRecord::capture(&build),
                                        ),
                                        identity: Some(crate::CreatureIdentity {
                                            corpse_identity: "item.corpse.test.sleeper"
                                                .parse()
                                                .unwrap(),
                                            name: "sleeper".into(),
                                            faction: "neutral".into(),
                                        }),
                                        ai: Some(crate::ai::AiProfile {
                                            idle: crate::behavior::IdleBehavior::Wait,
                                            ..crate::ai::AiProfile::default()
                                        }),
                                        nutrition: crate::nutrition::NutritionRequirement::Exempt,
                                        anatomy: None,
                                        body: None,
                                        known_identities: vec![],
                                        velocity: None,
                                        asset: None,
                                    },
                                }],
                            }],
                        },
                    }],
                },
            )]
            .into(),
        })
        .unwrap();
        game.register_activation_scope(PreparedScope {
            scope: "dungeon/1".into(),
            depth: 1,
            profile: "baseline".into(),
            members: [anchor.region].into(),
            cells: vec![anchor],
            protected: Default::default(),
            rooms: vec![PreparedRoomGroup {
                id: 1,
                cells: vec![anchor],
            }],
        })
        .unwrap();
        game.activate_initial_floor().unwrap();
        let records = game.activations_since(0).unwrap();
        let StageResult::Evaluated { attempts, .. } = &records[0].decisions[0].result else {
            panic!("floor birth stage must run");
        };
        let [PlacementDecision::Placed {
            entity: PopulationEntity::Actor { id: actor, .. },
            ..
        }] = attempts.as_slice()
        else {
            panic!("floor birth must produce exactly one sleeper");
        };
        let actor = *actor;
        assert_ne!(player, actor);
        assert_eq!(game.actors[&actor].natural_rest.unwrap().anchor, anchor);
        (game, player, actor)
    }

    #[test]
    fn checkpoint_preserves_lair_wake_deadline_and_resolved_anatomy() {
        let (mut game, player, actor) = born_sleeper();
        let delay = game.next_creature_event_tick().unwrap();
        game.act(player, crate::Action::Wait).unwrap();
        assert!((1..delay).contains(&game.tick));
        assert!(game.naturally_asleep(actor));

        let mut shared = crate::checkpoint::SharedState::default();
        let snapshot = game.checkpoint(&mut shared);
        let snapshot = serde_json::from_slice(&serde_json::to_vec(&snapshot).unwrap()).unwrap();
        let shared = serde_json::from_slice(&serde_json::to_vec(&shared).unwrap()).unwrap();

        let mut restored =
            crate::Game::restore_checkpoint(snapshot, &shared, game.content().clone()).unwrap();
        assert_eq!(restored.actors[&actor].anatomy, game.actors[&actor].anatomy);
        assert_eq!(
            restored.actors[&actor].natural_rest,
            game.actors[&actor].natural_rest
        );
        assert_eq!(restored.next_creature_event_tick(), Some(delay));
        while restored.tick < delay {
            let previous_tick = restored.tick;
            restored.act(player, crate::Action::Wait).unwrap();
            assert!(restored.tick > previous_tick);
        }
        assert_eq!(restored.tick, delay);
        assert_eq!(restored.next_scheduled_actor(), Some(actor));
    }

    fn set_awake(game: &mut Game, actor: ActorId, remaining: u64) {
        game.actors
            .get_mut(&actor)
            .unwrap()
            .natural_rest
            .as_mut()
            .unwrap()
            .phase = NaturalRest::Awake { remaining };
    }

    #[test]
    fn natural_rest_only_deliberate_idle_wait_resleeps_and_replays() {
        use crate::{Action, IntentionId};
        let (mut game, player, actor) = born_sleeper();
        set_awake(&mut game, actor, 0);
        game.act(player, Action::Wait).unwrap();
        assert_eq!(game.next_scheduled_actor(), Some(actor));
        let before = game.actors[&actor].natural_rest.unwrap();
        let alert_at = Location {
            region: before.anchor.region,
            position: tor_world::Position { x: 5, y: 0, z: 0 },
        };
        assert!(game.world.contains(alert_at));
        assert!(game.route_search(actor).unwrap().route(alert_at).is_err());
        let mut alerted = game.clone();
        alerted.actors.get_mut(&actor).unwrap().awareness.alert =
            Some(crate::awareness::LocationAlert {
                location: alert_at,
                expires: 10_000,
            });
        assert!(alerted.actors[&actor]
            .awareness
            .alert_at(alerted.tick)
            .is_some());

        let idle = game.choose_ai(actor).unwrap();
        let fallback = alerted.choose_ai(actor).unwrap();
        assert_eq!(idle.action, Action::Wait);
        assert_eq!(fallback.action, Action::Wait);
        assert!(idle.enter_lair_sleep);
        assert!(!fallback.enter_lair_sleep);
        assert_eq!(game.actors[&actor].natural_rest.unwrap(), before);

        let mut shared = crate::checkpoint::SharedState::default();
        let snapshot = game.checkpoint(&mut shared);
        let mut replayed =
            Game::restore_checkpoint(snapshot, &shared, game.content().clone()).unwrap();
        let id = IntentionId(99);
        let (action, live) = game.act_ai_with_intention(actor, id).unwrap();
        let replay = replayed
            .act_with_intention(actor, action, Some(id))
            .unwrap();
        assert_eq!(live, replay);
        assert_eq!(game, replayed);
        let rest = game.actors[&actor].natural_rest.unwrap();
        assert_eq!((rest.anchor, rest.room), (before.anchor, before.room));
        assert_ne!(rest.rng, before.rng);
        assert!((4_500..=9_000).contains(&rest.phase.next_wake().unwrap()));

        let (action, _) = alerted.act_ai_with_intention(actor, id).unwrap();
        assert_eq!(action, Action::Wait);
        assert_eq!(alerted.actors[&actor].natural_rest.unwrap(), before);
    }

    #[test]
    fn natural_rest_returns_to_its_room_only_after_minimum_awake_interval() {
        use crate::Action;
        let (mut game, player, actor) = born_sleeper();
        let rest = game.actors[&actor].natural_rest.unwrap();
        let outside = Location {
            position: tor_world::Position {
                x: 3,
                ..rest.anchor.position
            },
            ..rest.anchor
        };
        game.teleport(actor, outside).unwrap();
        set_awake(&mut game, actor, 1);
        game.act(player, Action::Wait).unwrap();
        assert_eq!(game.next_scheduled_actor(), Some(actor));
        assert_eq!(game.choose_ai(actor).unwrap().action, Action::Wait);
        set_awake(&mut game, actor, 0);
        let decision = game.choose_ai(actor).unwrap();
        assert_eq!(decision.action, Action::Move(tor_world::Direction::East));
        assert!(!decision.enter_lair_sleep);
        game.act(actor, decision.action).unwrap();
        assert_eq!(game.actors[&actor].location, rest.anchor);
        assert!(!game.naturally_asleep(actor));
    }

    #[test]
    fn frozen_sleeper_does_not_advance_or_schedule_wake() {
        let (mut game, actor, delay) = sleeper();
        let advance = 100;
        game.tick = advance;
        let region = game.actors[&actor].location.region;
        assert!(game.actors[&actor].ready_at < advance);
        game.freeze_region_for_body_return_test(region).unwrap();
        assert!(game.lifecycle_state_valid());
        assert_eq!(game.actors[&actor].ready_at, advance);
        assert_eq!(
            game.actors[&actor].natural_rest.unwrap().phase.next_wake(),
            Some(delay - advance)
        );
        assert!(game.next_creature_event_tick().is_none());
        game.tick = delay + 1_000;
        game.settle_actor_time(actor).unwrap();
        assert_eq!(
            game.actors[&actor].natural_rest.unwrap().phase.next_wake(),
            Some(delay - advance)
        );
        assert_eq!(game.next_scheduled_actor(), None);

        let now = game.tick;
        game.thaw_region_for_test(region).unwrap();
        assert!(game.lifecycle_state_valid());
        assert_eq!(game.actors[&actor].ready_at, now);
        assert_eq!(game.next_scheduled_actor(), None);
        assert_eq!(game.next_creature_event_tick(), Some(now + delay - advance));
        game.advance_to_next_decision().unwrap();
        assert_eq!(game.tick, now + delay - advance);
        assert_eq!(game.next_scheduled_actor(), Some(actor));
    }
}
