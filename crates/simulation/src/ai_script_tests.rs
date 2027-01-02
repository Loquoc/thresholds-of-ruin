//! Script AI inputs and hooks. Effects change what a creature knows or wants,
//! never which action it takes; the hooks report what creatures did.

use super::tests::{arena_with_rules, engage, kill, raised, strike, Arena};
use crate::ai::State;
use crate::behavior::MAX_FRIGHT_TICKS;
use crate::scripting::{
    ActorClass, Binding, FactSubject, FailureReason, FilterKey, HandlerId, HookCall, HookFact,
    HookHost, HookKind, HookOutput, HookPort, ScriptEffect, ScriptSetup, ScriptView,
    VariableSchema, WorkBudget,
};
use crate::{test_creatures, Action, ActorId, Game};
use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};

/// A cell of the room, which stands on a level of solid floor.
fn at(x: i32, y: i32) -> tor_world::Location {
    raised(x, y)
}

/// The judgment arena on a floor, so creatures can walk, with no doors.
fn arena(
    species: crate::creatures::Species,
    walls: &[(i32, i32)],
    _doors: &[(i32, i32)],
    heroes: &[(i32, i32)],
    foes: &[(i32, i32)],
) -> Arena {
    arena_with_rules(
        species,
        test_creatures::ruleset(),
        true,
        walls,
        &[],
        heroes,
        foes,
    )
}

/// Handler 0 records the facts it hears; handler 1 answers with whatever
/// effects a test queued, as one root invocation.
#[derive(Default)]
struct Host {
    heard: Mutex<Vec<HookFact>>,
    queued: Mutex<Vec<ScriptEffect>>,
}

impl HookHost for Host {
    fn dispatch(
        &self,
        view: ScriptView<'_>,
        call: HookCall<'_>,
        _budget: &mut WorkBudget,
    ) -> Result<HookOutput, FailureReason> {
        let effects = if call.handler == HandlerId(0) {
            self.heard.lock().unwrap().extend_from_slice(call.facts);
            vec![]
        } else {
            std::mem::take(&mut *self.queued.lock().unwrap())
        };
        Ok(HookOutput {
            effects,
            rng: view.state().rng(),
        })
    }
}

impl Host {
    fn facts(&self, kind: HookKind) -> Vec<(Option<ActorId>, FactSubject)> {
        self.heard
            .lock()
            .unwrap()
            .iter()
            .filter(|fact| fact.kind == kind)
            .map(|fact| (fact.actor, fact.subject.clone()))
            .collect()
    }
}

fn listen(kind: HookKind, key: FilterKey) -> Binding {
    Binding {
        kind,
        key,
        actors: ActorClass::Any,
        handler: HandlerId(0),
        owner: None,
        once: false,
    }
}

/// Install a host listening with `bindings`, plus the driver binding that
/// lets [`apply`] run effects.
fn scripted(game: &mut Game, mut bindings: Vec<Binding>) -> Arc<Host> {
    bindings.push(Binding {
        handler: HandlerId(1),
        ..listen(HookKind::RunStarted, FilterKey::Any)
    });
    game.install_scripts(ScriptSetup {
        handlers: 2,
        schema: VariableSchema::default(),
        bindings,
        defaults: vec![],
    })
    .unwrap();
    let host = Arc::new(Host::default());
    game.set_hook_host(HookPort::new(host.clone()));
    host
}

/// Run `effects` as one handler's answer. Returns the reasons any root was
/// rejected for; a rejected root changes nothing.
fn apply(game: &mut Game, host: &Host, effects: Vec<ScriptEffect>) -> Vec<FailureReason> {
    *host.queued.lock().unwrap() = effects;
    game.note_hook(
        HookKind::RunStarted,
        None,
        |_| Some(Default::default()),
        |_, _| Some(FactSubject::None),
    );
    game.settle_script_hooks().unwrap();
    game.take_script_report()
        .failures
        .into_iter()
        .map(|failure| failure.reason)
        .collect()
}

fn rejected(detail: &str) -> Vec<FailureReason> {
    vec![FailureReason::Invariant {
        effect: 0,
        detail: detail.into(),
    }]
}

/// Play turns until `creature` has taken one; heroes wait.
fn ai_turn(game: &mut Game, creature: ActorId) {
    for _ in 0..20 {
        let next = game.next_actor().unwrap();
        if game.combat.ai.contains_key(&next) {
            game.admit_ai_intention(next).unwrap();
            game.execute_next_intention().unwrap().outcome.unwrap();
        } else {
            game.act(next, Action::Wait).unwrap();
        }
        game.settle_script_hooks().unwrap();
        if next == creature {
            return;
        }
    }
    panic!("the creature never had a turn");
}

/// What a script effect must leave alone: where the creature is, its time
/// and what it has queued.
fn untouched_turn(game: &Game, creature: ActorId) -> (tor_world::Location, u64, bool) {
    (
        game.actors[&creature].location,
        game.actor_clock(creature),
        game.pending_intention(creature).is_some(),
    )
}

#[test]
fn an_alert_sends_even_an_incurious_creature_to_look_and_notes_it_once() {
    let mut species = test_creatures::species();
    species.behavior.investigate = false;
    species.behavior.disposition = crate::behavior::Disposition::Passive;
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(species, &[], &[], &[(1, 3)], &[(7, 3)]);
    let host = scripted(&mut game, vec![listen(HookKind::Alerted, FilterKey::Any)]);
    let creature = foes[0];
    let before = untouched_turn(&game, creature);
    let alert = |at| ScriptEffect::Alert {
        actor: creature,
        at,
    };
    assert!(apply(&mut game, &host, vec![alert(at(4, 1))]).is_empty());
    let clock = game.actor_clock(creature);
    assert_eq!(
        game.actors[&creature].awareness.alert_at(clock),
        Some(at(4, 1))
    );
    assert_eq!(untouched_turn(&game, creature), before);
    // Renewing the same alert is not news; a new place is.
    assert!(apply(&mut game, &host, vec![alert(at(4, 1))]).is_empty());
    assert!(apply(&mut game, &host, vec![alert(at(4, 5))]).is_empty());
    assert_eq!(
        host.facts(HookKind::Alerted),
        vec![
            (Some(creature), FactSubject::Alerted { at: at(4, 1) }),
            (Some(creature), FactSubject::Alerted { at: at(4, 5) }),
        ]
    );
    // A hero has no AI to alert, and nobody can be sent outside the world.
    assert_eq!(
        apply(
            &mut game,
            &host,
            vec![ScriptEffect::Alert {
                actor: heroes[0],
                at: at(4, 1),
            }]
        ),
        rejected("actor has no AI")
    );
    assert_eq!(
        apply(&mut game, &host, vec![alert(at(40, 1))]),
        rejected("unknown cell")
    );
}

#[test]
fn a_creature_engages_only_a_foe_it_perceives() {
    // A wall across the room hides the hero at (1, 3) from the creature at
    // (7, 3); the second hero at (6, 3) is in plain view.
    let wall: Vec<_> = (0..7).map(|y| (4, y)).collect();
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(
        test_creatures::species(),
        &wall,
        &[],
        &[(1, 3), (6, 3)],
        &[(7, 3)],
    );
    let host = scripted(&mut game, vec![listen(HookKind::Engaged, FilterKey::Any)]);
    let creature = foes[0];
    let engage_with = |target| ScriptEffect::Engage {
        actor: creature,
        target,
    };
    assert_eq!(
        apply(&mut game, &host, vec![engage_with(heroes[0])]),
        rejected("target not perceived")
    );
    assert_eq!(game.actors[&creature].behavior.engagement, None);
    assert_eq!(
        apply(&mut game, &host, vec![engage_with(creature)]),
        rejected("a creature cannot engage itself")
    );
    let before = untouched_turn(&game, creature);
    assert!(apply(&mut game, &host, vec![engage_with(heroes[1])]).is_empty());
    let engagement = game.actors[&creature].behavior.engagement.unwrap();
    assert_eq!(
        (engagement.target, engagement.location),
        (heroes[1], at(6, 3))
    );
    assert_eq!(untouched_turn(&game, creature), before);
    assert_eq!(
        host.facts(HookKind::Engaged),
        vec![(Some(creature), FactSubject::Foe { target: heroes[1] })]
    );
}

#[test]
fn calm_forgets_foes_fear_fright_provocation_and_alert() {
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(test_creatures::species(), &[], &[], &[(1, 3)], &[(7, 3)]);
    let host = scripted(&mut game, vec![]);
    let creature = foes[0];
    engage(&mut game, creature, heroes[0]);
    let clock = game.actor_clock(creature);
    {
        let mut actor = game.actors.get_mut(&creature).unwrap();
        actor.behavior.aggressive = true;
        actor.behavior.record_strike(
            heroes[0],
            crate::perception::ActorReferenceKind::Creature,
            3,
            clock,
        );
        actor.behavior.add_fear(clock, 20);
    }
    game.combat.ai.get_mut(&creature).unwrap().state = State::Flee;
    assert!(apply(
        &mut game,
        &host,
        vec![
            ScriptEffect::Alert {
                actor: creature,
                at: at(4, 1),
            },
            ScriptEffect::Frighten {
                actor: creature,
                ticks: NonZeroU64::new(500).unwrap(),
                from: None,
            },
        ]
    )
    .is_empty());
    assert!(apply(
        &mut game,
        &host,
        vec![ScriptEffect::Calm { actor: creature }]
    )
    .is_empty());
    let actor = &game.actors[&creature];
    assert_eq!(actor.behavior.engagement, None);
    assert!(!actor.behavior.aggressive);
    assert!(actor.behavior.foes.is_empty());
    assert_eq!(actor.behavior.morale, None);
    assert_eq!(actor.behavior.fright, None);
    assert_eq!(actor.awareness.alert, None);
    assert_eq!(game.combat.ai[&creature].state, State::Search);
}

#[test]
fn a_frightened_creature_flees_until_the_fright_runs_out() {
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(test_creatures::species(), &[], &[], &[(3, 3)], &[(4, 3)]);
    let host = scripted(&mut game, vec![listen(HookKind::Fled, FilterKey::Any)]);
    let creature = foes[0];
    engage(&mut game, creature, heroes[0]);
    // Unhurt and engaged beside its foe, it fights.
    assert_eq!(game.choose_ai(creature).unwrap().ai.state, State::Attack);
    let ticks = NonZeroU64::new(250).unwrap();
    let before = untouched_turn(&game, creature);
    assert!(apply(
        &mut game,
        &host,
        vec![ScriptEffect::Frighten {
            actor: creature,
            ticks,
            from: Some(at(3, 3)),
        }]
    )
    .is_empty());
    assert_eq!(untouched_turn(&game, creature), before);
    let until = before.1 + ticks.get();
    assert_eq!(game.choose_ai(creature).unwrap().ai.state, State::Flee);
    ai_turn(&mut game, creature);
    assert!(
        game.actors[&creature].location.position.x > 4,
        "it stepped away from the hero"
    );
    assert_eq!(host.facts(HookKind::Fled).len(), 1);
    while game.actor_clock(creature) < until {
        ai_turn(&mut game, creature);
    }
    // Still fleeing is not news, and a spent fright is dropped.
    assert_eq!(host.facts(HookKind::Fled).len(), 1);
    let decision = game.choose_ai(creature).unwrap();
    assert_ne!(decision.ai.state, State::Flee);
    assert_eq!(decision.behavior.fright, None);
}

#[test]
fn a_fright_is_bounded_and_needs_a_creature_and_a_known_cell() {
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(test_creatures::species(), &[], &[], &[(1, 3)], &[(7, 3)]);
    let host = scripted(&mut game, vec![]);
    let frighten = |actor, ticks, from| ScriptEffect::Frighten {
        actor,
        ticks: NonZeroU64::new(ticks).unwrap(),
        from,
    };
    assert_eq!(
        apply(
            &mut game,
            &host,
            vec![frighten(foes[0], MAX_FRIGHT_TICKS + 1, None)]
        ),
        rejected("fright too long")
    );
    assert_eq!(
        apply(&mut game, &host, vec![frighten(heroes[0], 100, None)]),
        rejected("actor has no AI")
    );
    assert_eq!(
        apply(
            &mut game,
            &host,
            vec![frighten(foes[0], 100, Some(at(40, 1)))]
        ),
        rejected("unknown cell")
    );
    assert_eq!(game.actors[&foes[0]].behavior.fright, None);
    assert!(apply(
        &mut game,
        &host,
        vec![frighten(foes[0], MAX_FRIGHT_TICKS, None)]
    )
    .is_empty());
    // Without a place to flee from, it flees from where it stood.
    assert_eq!(
        game.actors[&foes[0]]
            .behavior
            .fright_at(game.actor_clock(foes[0])),
        Some(at(7, 3))
    );
}

#[test]
fn a_named_profile_overrides_only_what_it_sets() {
    let species = test_creatures::species();
    let Arena {
        mut game,
        heroes: _,
        foes,
    } = arena(species.clone(), &[], &[], &[(1, 3)], &[(7, 3)]);
    game.content = crate::creatures::Content::with_ai_profiles(
        &game.content,
        std::collections::BTreeMap::from([(
            "coward".to_owned(),
            crate::ai::AiProfileOverride {
                flee_percent: Some(90),
                doors: Some(!species.behavior.doors),
                ..Default::default()
            },
        )]),
    );
    let host = scripted(&mut game, vec![]);
    let switch = |profile: &str| ScriptEffect::SetAiProfile {
        actor: foes[0],
        profile: profile.into(),
    };
    assert_eq!(
        apply(&mut game, &host, vec![switch("hero")]),
        rejected("unknown AI profile")
    );
    assert!(apply(&mut game, &host, vec![switch("coward")]).is_empty());
    let profile = &game.combat.ai[&foes[0]].profile;
    assert_eq!(profile.flee_percent, 90);
    assert_eq!(profile.doors, !species.behavior.doors);
    assert_eq!(
        (profile.care, profile.loot, profile.idle),
        (
            species.behavior.care,
            species.behavior.loot,
            species.behavior.idle
        )
    );
}

#[test]
fn creatures_note_what_they_take_up_and_give_up() {
    // The creature at (7, 3) sees the hero at (5, 3) and takes it up; the
    // hero then steps behind the wall and the creature's short memory of it
    // runs out.
    let mut species = test_creatures::species();
    species.behavior.disposition = crate::behavior::Disposition::Mean;
    species.behavior.memory_ticks = 150;
    let wall: Vec<_> = (0..6).map(|y| (4, y)).collect();
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(species, &wall, &[], &[(5, 6)], &[(7, 3)]);
    let host = scripted(
        &mut game,
        vec![
            listen(HookKind::Engaged, FilterKey::Any),
            listen(HookKind::LostTarget, FilterKey::Any),
        ],
    );
    let creature = foes[0];
    let hero = heroes[0];
    ai_turn(&mut game, creature);
    assert_eq!(
        host.facts(HookKind::Engaged),
        vec![(Some(creature), FactSubject::Foe { target: hero })]
    );
    game.teleport(hero, at(1, 3)).unwrap();
    game.teleport(creature, at(7, 3)).unwrap();
    for _ in 0..6 {
        if !host.facts(HookKind::LostTarget).is_empty() {
            break;
        }
        ai_turn(&mut game, creature);
        game.teleport(creature, at(7, 3)).unwrap();
    }
    assert_eq!(
        host.facts(HookKind::LostTarget),
        vec![(Some(creature), FactSubject::Foe { target: hero })]
    );
    assert_eq!(host.facts(HookKind::Engaged).len(), 1);
}

#[test]
fn a_dead_foe_is_not_a_lost_target() {
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(
        test_creatures::species(),
        &[],
        &[],
        &[(1, 3), (1, 5)],
        &[(7, 3)],
    );
    let host = scripted(
        &mut game,
        vec![listen(HookKind::LostTarget, FilterKey::Any)],
    );
    engage(&mut game, foes[0], heroes[1]);
    kill(&mut game, heroes[1]);
    ai_turn(&mut game, foes[0]);
    assert!(host.facts(HookKind::LostTarget).is_empty());
}

#[test]
fn a_bound_cell_hears_sounds_that_reach_it() {
    // A creature that keeps to itself stands still beside the hero's path.
    let mut species = test_creatures::species();
    species.behavior.disposition = crate::behavior::Disposition::Passive;
    species.behavior.idle = crate::behavior::IdleBehavior::Wait;
    species.behavior.investigate = false;
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(species, &[], &[], &[(1, 3)], &[(3, 3)]);
    let near = at(2, 1);
    let far = at(8, 6);
    let host = scripted(
        &mut game,
        vec![
            listen(HookKind::Heard, FilterKey::Cell(near)),
            listen(HookKind::Heard, FilterKey::Cell(far)),
        ],
    );
    let hero = heroes[0];
    while game.next_actor() != Some(hero) {
        let next = game.next_actor().unwrap();
        game.admit_ai_intention(next).unwrap();
        game.execute_next_intention().unwrap().outcome.unwrap();
    }
    assert_eq!(game.actors[&foes[0]].location, at(3, 3));
    // Footsteps into (2, 3), two steps from the near cell at (2, 1); the
    // far one is out of earshot.
    game.act(hero, Action::Move(tor_world::Direction::East))
        .unwrap();
    game.settle_script_hooks().unwrap();
    assert_eq!(
        host.facts(HookKind::Heard),
        vec![(
            Some(hero),
            FactSubject::Heard {
                at: near,
                from: at(2, 3),
                sound: crate::scripting::HeardSound::Footsteps,
                volume: crate::sound::FOOTSTEP_LOUDNESS - 2,
            }
        )]
    );
    // A blow is heard from both ends, (2, 3) and (3, 3); the near cell
    // hears it once, from the nearer one.
    host.heard.lock().unwrap().clear();
    let is_blow = |subject: &FactSubject| {
        matches!(
            subject,
            FactSubject::Heard {
                sound: crate::scripting::HeardSound::Attack,
                ..
            }
        )
    };
    for _ in 0..20 {
        if host
            .facts(HookKind::Heard)
            .iter()
            .any(|(_, subject)| is_blow(subject))
        {
            break;
        }
        strike(&mut game, hero, foes[0]);
        game.settle_script_hooks().unwrap();
    }
    let heard: Vec<_> = host
        .facts(HookKind::Heard)
        .into_iter()
        .filter(|(_, subject)| is_blow(subject))
        .collect();
    assert!(heard.iter().any(|(actor, subject)| *actor == Some(hero)
        && *subject
            == FactSubject::Heard {
                at: near,
                from: at(2, 3),
                sound: crate::scripting::HeardSound::Attack,
                volume: crate::sound::ATTACK_LOUDNESS - 2,
            }));
    assert_eq!(heard.len(), 1, "{heard:?}");
}

/// Have a script move the door at (5, 2) of `game`, and return what its
/// characters perceived.
fn script_door(game: &mut Game, host: &Host, open: bool) -> Vec<crate::perceived::Perceived> {
    game.take_script_report();
    *host.queued.lock().unwrap() = vec![ScriptEffect::SetDoor {
        at: crate::sound::tests::at(5, 2),
        open,
    }];
    game.note_hook(
        HookKind::RunStarted,
        None,
        |_| Some(Default::default()),
        |_, _| Some(FactSubject::None),
    );
    game.settle_script_hooks().unwrap();
    let report = game.take_script_report();
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    report.perceived.into_iter().map(|p| p.perceived).collect()
}

#[test]
fn a_door_a_script_moves_is_heard_by_anyone_near_it() {
    use crate::perceived::{HeardNoise, Perceived, SoundWay};
    use crate::sound::tests::{at, begin, room, sleep, spawn};
    let alert = |game: &Game, id: ActorId| game.actors[&id].awareness.alert.map(|a| a.location);
    // A pillar hides the door from the hero, who hears it around the corner.
    let mut game = room(true, 2, Some(false));
    game.set_wall(at(6, 1), true).unwrap();
    let hero = spawn(&mut game, 7, 0, "hero", "unit_subject");
    let guard = spawn(&mut game, 7, 4, "guard", "unit_subject");
    let neutral = spawn(&mut game, 3, 0, "neutral", "unit_subject");
    let far = spawn(&mut game, 11, 4, "guard", "unit_subject");
    begin(&mut game, hero, &[guard, neutral, far]);
    let host = scripted(
        &mut game,
        vec![listen(HookKind::Heard, FilterKey::Cell(at(6, 2)))],
    );
    let heard = |sound| {
        [Perceived::Heard {
            sound,
            way: SoundWay::South,
        }]
    };
    assert_eq!(
        script_door(&mut game, &host, true),
        heard(HeardNoise::DoorOpening)
    );
    assert_eq!(alert(&game, guard), Some(at(5, 2)));
    assert_eq!(alert(&game, neutral), Some(at(5, 2)), "nobody is to blame");
    assert_eq!(alert(&game, far), None, "eight steps away");
    assert_eq!(
        host.facts(HookKind::Heard),
        vec![(
            None,
            FactSubject::Heard {
                at: at(6, 2),
                from: at(5, 2),
                sound: crate::scripting::HeardSound::Door,
                volume: crate::sound::DOOR_LOUDNESS - 1,
            }
        )]
    );
    // A door already standing open makes no sound.
    assert_eq!(script_door(&mut game, &host, true), []);
    assert_eq!(
        script_door(&mut game, &host, false),
        heard(HeardNoise::DoorClosing)
    );

    // One that faces the door sees it move and is not told of the noise.
    let mut game = room(true, 2, Some(false));
    let hero = spawn(&mut game, 7, 2, "hero", "unit_subject");
    begin(&mut game, hero, &[]);
    let host = scripted(&mut game, vec![]);
    assert_eq!(script_door(&mut game, &host, true), []);

    // A sleeper rolls its own check, as for any other door.
    let mut game = room(true, 2, Some(false));
    let hero = spawn(&mut game, 7, 0, "hero", "unit_subject");
    let sleeper = spawn(&mut game, 7, 2, "neutral", "unit_subject");
    begin(&mut game, hero, &[sleeper]);
    sleep(&mut game, sleeper);
    let host = scripted(&mut game, vec![]);
    let woken: std::collections::BTreeSet<_> = (0..64)
        .map(|seed| {
            let mut trial = game.clone();
            trial.draws = crate::draws::Draws::new(seed);
            script_door(&mut trial, &host, true);
            !trial.naturally_asleep(sleeper)
        })
        .collect();
    assert_eq!(woken, [false, true].into());
}

#[test]
fn heard_takes_only_cell_filters() {
    let cell = FilterKey::Cell(at(1, 1));
    assert!(HookKind::Heard.accepts(&cell));
    for key in [
        FilterKey::Any,
        FilterKey::Region(tor_world::RegionId(1)),
        FilterKey::Actor(ActorId(1)),
    ] {
        assert!(!HookKind::Heard.accepts(&key), "{key:?}");
    }
    for kind in [
        HookKind::Alerted,
        HookKind::Engaged,
        HookKind::Fled,
        HookKind::LostTarget,
    ] {
        assert!(kind.accepts(&FilterKey::Any));
        assert!(kind.accepts(&cell));
        assert!(kind.accepts(&FilterKey::Actor(ActorId(1))));
        assert!(!kind.accepts(&FilterKey::Item(crate::ItemId(1))));
    }
}

/// A game through a checkpoint's serialized form.
pub(super) fn restore(game: &Game) -> Game {
    let mut shared = crate::checkpoint::SharedState::default();
    let checkpoint =
        serde_json::from_slice(&serde_json::to_vec(&game.checkpoint(&mut shared)).unwrap())
            .unwrap();
    let shared = serde_json::from_slice(&serde_json::to_vec(&shared).unwrap()).unwrap();
    Game::restore_checkpoint(checkpoint, &shared, game.content().clone()).unwrap()
}

#[test]
fn a_fright_is_saved_and_the_restored_game_plays_on_identically() {
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(test_creatures::species(), &[], &[], &[(3, 3)], &[(4, 3)]);
    let host = scripted(&mut game, vec![]);
    let creature = foes[0];
    engage(&mut game, creature, heroes[0]);
    assert!(apply(
        &mut game,
        &host,
        vec![ScriptEffect::Frighten {
            actor: creature,
            ticks: NonZeroU64::new(400).unwrap(),
            from: Some(at(3, 3)),
        }]
    )
    .is_empty());
    let saved = game.actors[&creature].behavior.fright;
    assert!(saved.is_some());
    let mut restored = restore(&game);
    assert_eq!(restored.actors[&creature].behavior.fright, saved);
    for _ in 0..4 {
        ai_turn(&mut game, creature);
        ai_turn(&mut restored, creature);
        assert_eq!(
            restored.actors[&creature].location,
            game.actors[&creature].location
        );
        assert_eq!(
            restored.actors[&creature].behavior,
            game.actors[&creature].behavior
        );
    }
}

#[test]
fn a_saved_fright_must_be_bounded_and_flee_from_a_known_cell() {
    let Arena { game, foes, .. } = arena(test_creatures::species(), &[], &[], &[(3, 3)], &[(4, 3)]);
    let creature = foes[0];
    let clock = game.actor_clock(creature);
    let unknown = tor_world::Location {
        region: tor_world::RegionId(99),
        position: tor_world::Position { x: 0, y: 0, z: 0 },
    };
    let with = |until, from| {
        let mut actor = game.actors[&creature].clone();
        actor.behavior.fright = Some(crate::behavior::Fright { until, from });
        game.behavior_valid(creature, &actor)
    };
    assert!(with(clock + MAX_FRIGHT_TICKS, at(3, 3)));
    assert!(!with(clock + MAX_FRIGHT_TICKS + 1, at(3, 3)));
    assert!(!with(clock + 10, unknown));
}

#[test]
fn a_script_moves_a_creatures_home_and_sets_and_ends_its_patrol() {
    let Arena { mut game, foes, .. } = arena(
        test_creatures::species(),
        &[(7, 0), (7, 1), (8, 1)],
        &[],
        &[(8, 0)],
        &[(1, 3)],
    );
    let host = scripted(&mut game, vec![]);
    let creature = foes[0];
    let before = untouched_turn(&game, creature);
    assert!(apply(
        &mut game,
        &host,
        vec![
            ScriptEffect::SetHome {
                actor: creature,
                at: at(6, 5),
            },
            ScriptEffect::SetPatrol {
                actor: creature,
                points: vec![at(1, 3), at(1, 5)],
            },
        ]
    )
    .is_empty());
    // Like the other AI effects, these change what it wants, not its turn.
    assert_eq!(untouched_turn(&game, creature), before);
    let haunt = &game.actors[&creature].behavior.haunt;
    assert_eq!(haunt.home, Some(at(6, 5)));
    let patrol = haunt.patrol.as_ref().unwrap();
    assert_eq!(
        (patrol.points.clone(), patrol.next),
        (vec![at(1, 3), at(1, 5)], 0)
    );
    // It stands on its first point: it pauses there, then walks south.
    ai_turn(&mut game, creature);
    assert_eq!(game.actors[&creature].location, at(1, 3));
    ai_turn(&mut game, creature);
    assert_eq!(game.actors[&creature].location, at(1, 4));
    // No cells end the patrol.
    assert!(apply(
        &mut game,
        &host,
        vec![ScriptEffect::SetPatrol {
            actor: creature,
            points: vec![],
        }]
    )
    .is_empty());
    assert_eq!(game.actors[&creature].behavior.haunt.patrol, None);
}

#[test]
fn a_pack_effect_puts_a_creature_in_a_pack_or_none() {
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(test_creatures::species(), &[], &[], &[(1, 3)], &[(7, 3)]);
    let host = scripted(&mut game, vec![]);
    let creature = foes[0];
    let before = untouched_turn(&game, creature);
    let pack = |actor, pack| ScriptEffect::SetPack { actor, pack };
    assert!(apply(&mut game, &host, vec![pack(creature, Some(7))]).is_empty());
    // Like the other AI effects, it changes what the creature wants, not its turn.
    assert_eq!(untouched_turn(&game, creature), before);
    assert_eq!(game.actors[&creature].behavior.haunt.pack, Some(7));
    let view = crate::scripting::ScriptView {
        game: &game,
        state: game.script.as_ref().unwrap(),
    };
    assert_eq!((view.pack(creature), view.pack(heroes[0])), (Some(7), None));
    assert!(apply(&mut game, &host, vec![pack(creature, None)]).is_empty());
    assert_eq!(game.actors[&creature].behavior.haunt.pack, None);
    assert_eq!(
        apply(&mut game, &host, vec![pack(heroes[0], Some(7))]),
        rejected("actor has no AI")
    );
}

#[test]
fn home_and_patrol_effects_need_a_creature_and_known_cells() {
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(test_creatures::species(), &[], &[], &[(1, 3)], &[(7, 3)]);
    let host = scripted(&mut game, vec![]);
    let creature = foes[0];
    let home = |actor, at| ScriptEffect::SetHome { actor, at };
    let patrol = |actor, points| ScriptEffect::SetPatrol { actor, points };
    assert_eq!(
        apply(&mut game, &host, vec![home(heroes[0], at(2, 2))]),
        rejected("actor has no AI")
    );
    assert_eq!(
        apply(&mut game, &host, vec![home(creature, at(40, 1))]),
        rejected("unknown cell")
    );
    assert_eq!(
        apply(
            &mut game,
            &host,
            vec![patrol(creature, vec![at(2, 2), at(40, 1)])]
        ),
        rejected("unknown cell")
    );
    assert_eq!(
        apply(
            &mut game,
            &host,
            vec![patrol(
                creature,
                vec![at(2, 2); crate::behavior::MAX_PATROL_POINTS + 1]
            )]
        ),
        rejected("too many patrol points")
    );
    assert_eq!(
        apply(&mut game, &host, vec![patrol(heroes[0], vec![])]),
        rejected("actor has no AI")
    );
    let haunt = &game.actors[&creature].behavior.haunt;
    assert_eq!((haunt.home, haunt.patrol.clone()), (Some(at(7, 3)), None));
}
