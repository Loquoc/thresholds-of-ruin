//! Sound and alarms through captured attacks, ordinary actions and AI turns.
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;
use std::sync::Mutex;

use tor_world::{Extent, Location, Position, Region, RegionId, World};

use super::{footstep_loudness, Sound, ATTACK_LOUDNESS, WAKE_LOUDNESS};
use crate::attributes::Skill;
use crate::behavior::Disposition;
use crate::content_ids::AbilityId;
use crate::creatures::{CreatureSize, DisplacementProfile, Species};
use crate::natural_rest::LairRest;
use crate::scripting::*;
use crate::test_creatures;
use crate::{Action, ActorId, Direction, Game};

pub(crate) fn at(x: i32, y: i32) -> Location {
    Location {
        region: RegionId(1),
        position: Position { x, y, z: 0 },
    }
}

/// The test species under another identity, changed by `edit`.
fn variant(id: &str, edit: impl FnOnce(&mut Species)) -> Species {
    let mut species = test_creatures::species();
    species.id = crate::content_ids::SpeciesId::new(id).unwrap();
    edit(&mut species);
    species
}

/// A species of this body size.
fn sized(species: &mut Species, size: CreatureSize) {
    species.displacement = Some(DisplacementProfile {
        size,
        anchored: false,
    });
}

/// Every species these tests spawn: the mean test species and its variants.
fn content() -> std::sync::Arc<crate::creatures::Content> {
    let flying = crate::rules::Modifier {
        cancellable: false,
        scope: crate::rules::Scope::Always,
        op: crate::rules::ModifierOp::Locomotion {
            value: crate::locomotion::LocomotionValue::Flying { enabled: true },
        },
    };
    let keen = test_creatures::add(
        crate::rules::Stat::Attribute {
            attribute: crate::attributes::Attribute::Awareness,
        },
        9,
    );
    let species = [
        test_creatures::species(),
        variant("passive", |s| s.behavior.disposition = Disposition::Passive),
        variant("incurious", |s| {
            s.behavior.disposition = Disposition::Passive;
            s.behavior.investigate = false;
        }),
        variant("mean_incurious", |s| s.behavior.investigate = false),
        variant("silent", |s| s.behavior.alarm = false),
        variant("keen", |s| s.modifiers.push(keen)),
        variant("flier", |s| s.modifiers.push(flying)),
        variant("small", |s| sized(s, CreatureSize::Small)),
        variant("medium", |s| sized(s, CreatureSize::Medium)),
        variant("large", |s| sized(s, CreatureSize::Large)),
    ];
    crate::creatures::Content::new(
        test_creatures::ruleset(),
        crate::creatures::ScenarioCatalog {
            species: species.into_iter().map(|s| (s.id.clone(), s)).collect(),
            templates: BTreeMap::new(),
        },
    )
    .unwrap()
}

/// A lit 12x5 room. `wall` stands at x = 5 over every row but `gap`, where
/// a door stands if `door` is given (open or closed).
pub(crate) fn room(wall: bool, gap: i32, door: Option<bool>) -> Game {
    let mut world = World::new(vec![], vec![]).unwrap();
    world
        .add_region(Region {
            id: RegionId(1),
            name: "room".into(),
            bounds: Extent::new(12, 5, 1).unwrap(),
        })
        .unwrap();
    let mut game = Game::new(world, 42, content());
    if wall {
        for y in (0..5).filter(|y| *y != gap) {
            game.set_wall(at(5, y), true).unwrap();
        }
    }
    if let Some(open) = door {
        game.world.place_door(at(5, gap), 9, open, 1).unwrap();
    }
    game
}

/// Spawn one of [`content`]'s species: `unit_subject` is the mean default.
pub(crate) fn spawn(game: &mut Game, x: i32, y: i32, faction: &str, species: &str) -> ActorId {
    spawn_skilled(game, x, y, faction, species, Skill::Deception)
}

/// As [`spawn`], with a first rank in `skill`.
fn spawn_skilled(
    game: &mut Game,
    x: i32,
    y: i32,
    faction: &str,
    species: &str,
    skill: Skill,
) -> ActorId {
    let id = game
        .spawn_actor(at(x, y), NonZeroU64::new(100).unwrap())
        .unwrap();
    let build = crate::creatures::CreatureBuild::new(
        game.content.clone(),
        crate::content_ids::SpeciesId::new(species).unwrap(),
        crate::progression::HdLedger::new(vec![crate::progression::HitDie::new(
            crate::progression::HdSource::Racial,
            42,
        )])
        .unwrap(),
        crate::attributes::ManaBinding::Intellect,
        [skill, Skill::Persuasion],
    )
    .unwrap();
    game.configure_creature(
        id,
        crate::CreatureIdentity {
            corpse_identity: "item.corpse.test.figure".parse().unwrap(),
            name: "figure".into(),
            faction: faction.into(),
        },
        build,
    )
    .unwrap();
    id
}

/// Make `hero` the run's character, `guard` hostile to `hero`, and give
/// every actor in `ai` an AI.
pub(crate) fn begin(game: &mut Game, hero: ActorId, ai: &[ActorId]) {
    game.configure_run(
        hero,
        BTreeSet::from([hero]),
        BTreeMap::from([("guard".into(), BTreeSet::from(["hero".into()]))]),
    )
    .unwrap();
    for id in ai {
        game.configure_ai(*id, crate::ai::AiProfile::general())
            .unwrap();
    }
    game.refresh_navigation();
}

fn alert(game: &Game, id: ActorId) -> Option<Location> {
    game.actors[&id].awareness.alert.map(|alert| alert.location)
}

pub(crate) fn sleep(game: &mut Game, id: ActorId) {
    let anchor = game.actors[&id].location;
    game.actors.get_mut(&id).unwrap().natural_rest = Some(LairRest::new(anchor, 1, 42));
    assert!(game.naturally_asleep(id));
}

/// Give `ability` an authored sound in this game's rules.
pub(crate) fn author_sound(game: &mut Game, ability: &AbilityId, loudness: u8) {
    let mut document = game.content.rules().document().clone();
    let definition = document.abilities.iter_mut().find(|a| a.id == *ability);
    definition.unwrap().sound = Some(loudness);
    let mut content = (*game.content).clone();
    content.rules = crate::rules::Ruleset::validate(document).unwrap();
    game.content = std::sync::Arc::new(content);
}

/// A script that records every sound reaching one cell.
#[derive(Default)]
pub(crate) struct Ear(Mutex<Vec<FactSubject>>);

impl HookHost for Ear {
    fn dispatch(
        &self,
        view: ScriptView<'_>,
        call: HookCall<'_>,
        _budget: &mut WorkBudget,
    ) -> Result<HookOutput, FailureReason> {
        let facts = call.facts.iter().map(|fact| fact.subject.clone());
        self.0.lock().unwrap().extend(facts);
        Ok(HookOutput {
            effects: vec![],
            rng: view.state().rng(),
        })
    }
}

impl Ear {
    pub(crate) fn at(game: &mut Game, cell: Location) -> std::sync::Arc<Self> {
        game.install_scripts(ScriptSetup {
            handlers: 1,
            schema: VariableSchema::default(),
            bindings: vec![Binding {
                kind: HookKind::Heard,
                key: FilterKey::Cell(cell),
                actors: ActorClass::Any,
                handler: HandlerId(0),
                owner: None,
                once: false,
            }],
            defaults: vec![],
        })
        .unwrap();
        let ear = std::sync::Arc::new(Self::default());
        game.set_hook_host(HookPort::new(ear.clone()));
        ear
    }

    /// Where each sound of this kind heard since the last call came from,
    /// and its volume at the ear.
    pub(crate) fn heard(&self, game: &mut Game, kind: HeardSound) -> Vec<(Location, u8)> {
        game.settle_script_hooks().unwrap();
        std::mem::take(&mut *self.0.lock().unwrap())
            .into_iter()
            .filter_map(|fact| match fact {
                FactSubject::Heard {
                    from,
                    sound,
                    volume,
                    ..
                } if sound == kind => Some((from, volume)),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn an_ability_is_heard_as_far_as_its_authored_sound_by_listeners_hostile_to_its_user() {
    let ability = AbilityId::new("brace_for_impact").unwrap();
    let mut game = room(false, 0, None);
    let hero = spawn(&mut game, 1, 0, "hero", "unit_subject");
    let near = spawn(&mut game, 9, 0, "guard", "unit_subject");
    let far = spawn(&mut game, 9, 1, "guard", "unit_subject");
    let friend = spawn(&mut game, 3, 4, "neutral", "unit_subject");
    begin(&mut game, hero, &[near, far, friend]);
    let silent = game.clone();
    game.emit_ability_sound(hero, at(1, 0), &ability).unwrap();
    assert_eq!(game, silent, "no authored sound");
    author_sound(&mut game, &ability, 8);
    game.emit_ability_sound(hero, at(1, 0), &ability).unwrap();
    assert_eq!(alert(&game, near), Some(at(1, 0)), "eight steps away");
    assert_eq!(alert(&game, far), None, "nine steps away");
    assert_eq!(alert(&game, friend), None, "not hostile to the user");
}

#[test]
fn a_quiet_ability_never_disturbs_a_sleeper_and_a_loud_one_may_wake_it() {
    let ability = AbilityId::new("brace_for_impact").unwrap();
    let mut base = room(false, 0, None);
    let hero = spawn(&mut base, 2, 2, "hero", "unit_subject");
    let sleeper = spawn(&mut base, 4, 2, "guard", "unit_subject");
    begin(&mut base, hero, &[sleeper]);
    sleep(&mut base, sleeper);
    for (loudness, expected) in [
        (WAKE_LOUDNESS - 1, BTreeSet::from([false])),
        (WAKE_LOUDNESS, BTreeSet::from([false, true])),
    ] {
        author_sound(&mut base, &ability, loudness);
        let woken: BTreeSet<_> = (0..64)
            .map(|seed| {
                let mut trial = base.clone();
                trial.draws = crate::draws::Draws::new(seed);
                trial.emit_ability_sound(hero, at(2, 2), &ability).unwrap();
                !trial.naturally_asleep(sleeper)
            })
            .collect();
        assert_eq!(woken, expected, "loudness {loudness}");
    }
}

#[test]
fn an_authored_ability_sound_carries_one_to_ten_steps() {
    let document = test_creatures::ruleset().document().clone();
    for (loudness, accepted) in [(0, false), (1, true), (10, true), (11, false), (255, false)] {
        let mut document = document.clone();
        document.abilities[0].sound = Some(loudness);
        let result = crate::rules::Ruleset::validate(document);
        assert_eq!(result.is_ok(), accepted, "{loudness}");
    }
}

#[test]
fn a_closed_door_muffles_a_fight_to_its_nearer_cell_and_an_open_one_does_not() {
    // The attacker strikes east at (3, 2) -> (4, 2); the listener waits at
    // (7, 2) beyond the door at (5, 2). Through the closed door the attacker
    // is 7 steps away and the impact 6; through the open one 4 and 3.
    for (open, expected) in [(false, at(4, 2)), (true, at(3, 2))] {
        let mut game = room(true, 2, Some(open));
        let hero = spawn(&mut game, 3, 2, "hero", "unit_subject");
        let target = spawn(&mut game, 4, 2, "neutral", "unit_subject");
        let listener = spawn(&mut game, 7, 2, "guard", "unit_subject");
        begin(&mut game, hero, &[listener]);
        let field = game.sound_field(at(3, 2), ATTACK_LOUDNESS);
        assert_eq!(field.steps(at(7, 2)), Some(if open { 4 } else { 7 }));
        let witness = game.capture_attack_awareness(hero, target).unwrap();
        assert_eq!(
            witness.alerts(),
            vec![(listener, Some(expected))],
            "door open: {open}"
        );
    }
}

#[test]
fn a_fight_around_a_corner_is_heard_and_one_too_far_around_it_is_not() {
    // Around the wall's end through the gap at (5, 4): from (4, 3) the
    // listener at (6, 2) is 5 steps away; from (2, 0) it is 11.
    let mut game = room(true, 4, None);
    let hero = spawn(&mut game, 4, 3, "hero", "unit_subject");
    let target = spawn(&mut game, 2, 0, "neutral", "unit_subject");
    let listener = spawn(&mut game, 6, 2, "guard", "unit_subject");
    begin(&mut game, hero, &[listener]);
    assert_eq!(
        game.attack_sound_alert(listener, at(4, 3), None).unwrap(),
        Some(at(4, 3))
    );
    assert_eq!(
        game.attack_sound_alert(listener, at(2, 0), None).unwrap(),
        None
    );
    let witness = game.capture_attack_awareness(target, hero).unwrap();
    assert_eq!(
        witness.alerts(),
        vec![(listener, Some(at(4, 3)))],
        "only the impact beside the corner is heard"
    );
}

#[test]
fn keener_awareness_hears_farther() {
    let game = room(false, 0, None);
    let field = game.sound_field(at(0, 0), ATTACK_LOUDNESS);
    let mut game = game;
    let plain = spawn(&mut game, 7, 0, "guard", "unit_subject");
    let sharp = spawn(&mut game, 7, 1, "guard", "keen");
    assert_eq!(game.actors[&plain].hearing_bonus(), 0);
    assert_eq!(game.actors[&sharp].hearing_bonus(), 2);
    // Seven and eight steps: beyond an attack's six, within six plus two.
    assert!(!game.actors[&plain].hears(&field, ATTACK_LOUDNESS));
    assert!(game.actors[&sharp].hears(&field, ATTACK_LOUDNESS));
}

#[test]
fn investigate_lets_a_passive_creature_take_an_alert_unless_switched_off() {
    let mut game = room(false, 0, None);
    let hero = spawn(&mut game, 0, 0, "hero", "unit_subject");
    let passive = spawn(&mut game, 3, 0, "guard", "passive");
    let quiet = spawn(&mut game, 3, 1, "guard", "incurious");
    let mean = spawn(&mut game, 3, 2, "guard", "mean_incurious");
    begin(&mut game, hero, &[passive, quiet, mean]);
    assert!(game.install_location_alert(passive, at(0, 0)).unwrap());
    assert!(!game.install_location_alert(quiet, at(0, 0)).unwrap());
    assert!(
        game.install_location_alert(mean, at(0, 0)).unwrap(),
        "a mean creature always heeds a sound"
    );
    assert_eq!(alert(&game, passive), Some(at(0, 0)));
    assert_eq!(alert(&game, quiet), None);
}

#[test]
fn footsteps_alert_only_nearby_listeners_hostile_to_the_walker() {
    let mut game = room(false, 0, None);
    let hero = spawn(&mut game, 2, 2, "hero", "unit_subject");
    let near = spawn(&mut game, 5, 2, "guard", "unit_subject");
    let far = spawn(&mut game, 9, 2, "guard", "unit_subject");
    let friend = spawn(&mut game, 3, 4, "neutral", "unit_subject");
    begin(&mut game, hero, &[near, far, friend]);
    let before = crate::diagnostics::work_counts();
    game.act(hero, Action::Move(Direction::East)).unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(game.actors[&hero].location, at(3, 2));
    assert_eq!(alert(&game, near), Some(at(3, 2)), "two steps away");
    assert_eq!(alert(&game, far), None, "six steps away");
    assert_eq!(alert(&game, friend), None, "not hostile to the walker");
    assert_eq!(after.sounds_emitted - before.sounds_emitted, 1);
    assert_eq!(after.sounds_heeded - before.sounds_heeded, 1);
}

/// The farthest a mean listener stands from the cell `walker` steps into and
/// still takes an alert from the step.
fn footstep_reach(walker: &str, skill: Skill) -> i32 {
    (1..=8)
        .take_while(|steps| {
            let mut game = room(false, 0, None);
            let hero = spawn_skilled(&mut game, 1, 2, "hero", walker, skill);
            let listener = spawn(&mut game, 2 + steps, 2, "guard", "unit_subject");
            begin(&mut game, hero, &[listener]);
            // Start from no alert: only the step itself may install one.
            game.actors.awareness_mut(&listener).unwrap().alert = None;
            game.act(hero, Action::Move(Direction::East)).unwrap();
            assert_eq!(game.actors[&hero].location, at(2, 2));
            alert(&game, listener) == Some(at(2, 2))
        })
        .last()
        .unwrap_or(0)
}

#[test]
fn a_walker_s_size_and_stealth_set_how_far_its_footsteps_carry() {
    for (walker, skill, reach) in [
        ("unit_subject", Skill::Deception, 3),
        ("small", Skill::Deception, 2),
        ("medium", Skill::Deception, 3),
        ("large", Skill::Deception, 4),
        ("unit_subject", Skill::Stealth, 2),
        ("small", Skill::Stealth, 1),
        ("large", Skill::Stealth, 3),
    ] {
        let heard = footstep_reach(walker, skill);
        assert_eq!(heard, reach, "{walker}, {skill:?}");
    }
}

#[test]
fn footstep_loudness_falls_with_stealth_rank_but_never_to_silence() {
    use CreatureSize::{Colossal, Huge, Large, Medium, Small, Tiny};
    for (size, by_rank) in [
        (None, [3, 2, 2, 1, 1, 1]),
        (Some(Tiny), [2, 1, 1, 1, 1, 1]),
        (Some(Small), [2, 1, 1, 1, 1, 1]),
        (Some(Medium), [3, 2, 2, 1, 1, 1]),
        (Some(Large), [4, 3, 3, 2, 2, 2]),
        (Some(Huge), [4, 3, 3, 2, 2, 2]),
        (Some(Colossal), [4, 3, 3, 2, 2, 2]),
    ] {
        for (rank, loudness) in (0u8..).zip(by_rank) {
            assert_eq!(footstep_loudness(size, rank), loudness, "{size:?} {rank}");
        }
    }
}

#[test]
fn a_flying_walker_makes_no_footsteps() {
    let mut game = room(false, 0, None);
    let hero = spawn(&mut game, 2, 2, "hero", "flier");
    let near = spawn(&mut game, 5, 2, "guard", "unit_subject");
    begin(&mut game, hero, &[near]);
    assert!(game.actors[&hero].moves_silently());
    let before = crate::diagnostics::work_counts();
    game.act(hero, Action::Move(Direction::East)).unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(game.actors[&hero].location, at(3, 2));
    assert_eq!(alert(&game, near), None);
    assert_eq!(after.sounds_emitted, before.sounds_emitted);
}

#[test]
fn a_door_alerts_a_hostile_listener_behind_it() {
    // The listener stands behind the wall, out of sight, three steps from
    // the door the hero opens.
    let mut game = room(true, 2, Some(false));
    let hero = spawn(&mut game, 4, 2, "hero", "unit_subject");
    let listener = spawn(&mut game, 7, 1, "guard", "unit_subject");
    begin(&mut game, hero, &[listener]);
    game.act(
        hero,
        Action::SetDoor {
            door: 9,
            open: true,
        },
    )
    .unwrap();
    assert!(game.world.door(at(5, 2)).unwrap().open);
    assert_eq!(alert(&game, listener), Some(at(5, 2)));
}

#[test]
fn only_a_loud_sound_can_wake_a_sleeper_and_only_on_a_passed_check() {
    let mut game = room(false, 0, None);
    let hero = spawn(&mut game, 2, 2, "hero", "unit_subject");
    let sleeper = spawn(&mut game, 4, 2, "guard", "unit_subject");
    begin(&mut game, hero, &[sleeper]);
    sleep(&mut game, sleeper);
    // Footsteps are below the wake loudness: no check and no draw.
    let draws = game.draws.clone();
    game.emit_sound(
        hero,
        at(3, 2),
        Sound::Footsteps {
            loudness: 3,
            from: at(2, 2),
        },
    )
    .unwrap();
    assert!(game.naturally_asleep(sleeper));
    assert_eq!(alert(&game, sleeper), None);
    assert_eq!(game.draws.clone(), draws);
    // A door makes the sleeper roll its own check: some seeds wake it with
    // an alert, others leave it asleep without one.
    let outcomes: BTreeSet<_> = (0..64)
        .map(|seed| {
            let mut trial = game.clone();
            trial.draws = crate::draws::Draws::new(seed);
            trial
                .emit_sound(hero, at(3, 2), Sound::Door { open: true })
                .unwrap();
            let awake = !trial.naturally_asleep(sleeper);
            assert_eq!(alert(&trial, sleeper).is_some(), awake, "seed {seed}");
            awake
        })
        .collect();
    assert_eq!(outcomes, BTreeSet::from([false, true]));
}

/// Park every actor but `id`, then run one admitted AI turn for it.
pub(crate) fn ai_turn(game: &mut Game, id: ActorId) {
    let others: Vec<_> = game.actors.keys().copied().filter(|a| *a != id).collect();
    for other in others {
        game.actors.get_mut(&other).unwrap().ready_at = game.tick + 1000;
    }
    game.admit_ai_intention(id).unwrap();
    game.execute_next_intention().unwrap().outcome.unwrap();
}

#[test]
fn an_alarm_wakes_and_alerts_allies_once_when_a_guard_first_engages() {
    for alarm in [true, false] {
        // The guard at (2, 2) strikes the hero beside it; the sleepers behind
        // the wall are 9 and 10 steps away through the gap at (5, 4).
        let mut game = room(true, 4, None);
        let hero = spawn(&mut game, 1, 2, "hero", "unit_subject");
        let species = if alarm { "unit_subject" } else { "silent" };
        let guard = spawn(&mut game, 2, 2, "guard", species);
        let ally = spawn(&mut game, 7, 2, "guard", "unit_subject");
        let stranger = spawn(&mut game, 8, 2, "stranger", "unit_subject");
        begin(&mut game, hero, &[guard, ally, stranger]);
        sleep(&mut game, ally);
        sleep(&mut game, stranger);
        assert!(game.allied(ally, guard) && !game.allied(stranger, guard));
        ai_turn(&mut game, guard);
        assert!(
            game.actors[&guard]
                .engagement_at(game.actor_clock(guard))
                .is_some(),
            "positive fixture: the guard engaged the hero"
        );
        assert_eq!(!game.naturally_asleep(ally), alarm, "alarm: {alarm}");
        assert_eq!(game.actors[&guard].location, at(2, 2));
        assert_eq!(alert(&game, ally), alarm.then_some(at(2, 2)));
        assert!(game.naturally_asleep(stranger), "not an ally");
        assert_eq!(alert(&game, stranger), None);
        if alarm {
            // Engaged already, the guard does not shout again.
            game.actors.awareness_mut(&ally).unwrap().alert = None;
            ai_turn(&mut game, guard);
            assert_eq!(alert(&game, ally), None);
        }
    }
}
