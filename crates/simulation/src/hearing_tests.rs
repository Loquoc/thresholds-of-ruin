//! What a player's character is told it hears, and what it is not.
use super::QUIET_TICKS;
use crate::scripting::{Audience, MessageSegment};
use crate::sound::tests::{ai_turn, at, begin, room, sleep, spawn};
use crate::{Action, ActorId, Direction, Game};

/// Every line told since the last call, each to `hero` alone.
fn told(game: &mut Game, hero: ActorId) -> Vec<String> {
    game.take_script_report()
        .gameplay_narration
        .into_iter()
        .map(|cue| {
            assert_eq!(cue.audience, Audience::Actor(hero));
            match cue.segments.as_slice() {
                [MessageSegment::Text(text)] => text.clone(),
                other => panic!("one line of text, not {other:?}"),
            }
        })
        .collect()
}

fn set_door(open: bool) -> Action {
    Action::SetDoor { door: 9, open }
}

/// `actor` acts now, whoever else is ready.
fn act(game: &mut Game, actor: ActorId, action: Action) {
    let tick = game.tick;
    let ids: Vec<_> = game.actors.keys().copied().collect();
    for id in ids {
        game.actors.get_mut(&id).unwrap().ready_at = tick + 1;
    }
    game.actors.get_mut(&actor).unwrap().ready_at = tick;
    game.act(actor, action).unwrap();
}

/// A fight's sounds as an ordinary attack reports them.
fn blow(game: &mut Game, attacker: ActorId, target: ActorId) {
    let parties = [attacker, target];
    let fresh = game.fight_is_fresh(&parties);
    let origins = parties.map(|id| game.actors[&id].location);
    game.tell_of_sound(
        &parties,
        &origins,
        crate::sound::ATTACK_LOUDNESS,
        super::Noise::Fighting { fresh },
    )
    .unwrap();
}

#[test]
fn a_character_hears_an_unseen_door_and_which_way_it_lies() {
    // The door at (5, 2) stands west and two rows off; the wall hides the
    // guard who moves it.
    for (open, text) in [
        (true, "You hear a door open to the southwest."),
        (false, "You hear a door close to the southwest."),
    ] {
        let mut game = room(true, 2, Some(!open));
        let hero = spawn(&mut game, 7, 0, "hero", "unit_subject");
        let guard = spawn(&mut game, 4, 2, "guard", "unit_subject");
        begin(&mut game, hero, &[]);
        game.take_script_report();
        act(&mut game, guard, set_door(open));
        assert_eq!(told(&mut game, hero), [text]);
    }
}

#[test]
fn the_way_follows_the_sound_s_path_and_the_character_s_own_frame() {
    // The guard stands due west behind the wall; its cry comes around the
    // wall's end at (5, 4), two rows south.
    for (orientation, text) in [
        (0, "You hear a cry to the southwest."),
        // Turned about the vertical axis, the same way has another name.
        (1, "You hear a cry to the southeast."),
        (2, "You hear a cry to the northeast."),
        (3, "You hear a cry to the northwest."),
    ] {
        let mut game = room(true, 4, None);
        let hero = spawn(&mut game, 7, 2, "hero", "unit_subject");
        let guard = spawn(&mut game, 2, 2, "guard", "unit_subject");
        begin(&mut game, hero, &[]);
        game.actors.get_mut(&hero).unwrap().orientation = orientation;
        game.take_script_report();
        game.emit_sound(guard, at(2, 2), crate::sound::Sound::Shout)
            .unwrap();
        assert_eq!(told(&mut game, hero), [text], "{orientation}");
    }
}

#[test]
fn a_character_is_not_told_of_what_it_sees_does_or_cannot_hear() {
    // In the open the hero sees the guard step beside it.
    let mut game = room(false, 0, None);
    let hero = spawn(&mut game, 2, 2, "hero", "unit_subject");
    let guard = spawn(&mut game, 4, 2, "guard", "unit_subject");
    begin(&mut game, hero, &[]);
    game.take_script_report();
    act(&mut game, guard, Action::Move(Direction::North));
    assert_eq!(told(&mut game, hero), [""; 0], "seen");
    act(&mut game, hero, Action::Move(Direction::South));
    assert_eq!(told(&mut game, hero), [""; 0], "its own steps");

    // A door eight steps off is out of earshot.
    let mut game = room(true, 2, Some(false));
    let hero = spawn(&mut game, 11, 0, "hero", "unit_subject");
    let guard = spawn(&mut game, 4, 2, "guard", "unit_subject");
    begin(&mut game, hero, &[]);
    game.take_script_report();
    act(&mut game, guard, set_door(true));
    assert_eq!(told(&mut game, hero), [""; 0], "too far");

    // Asleep, or the door moved by one of its own.
    for (asleep, faction) in [(true, "guard"), (false, "hero")] {
        let mut game = room(true, 2, Some(false));
        let hero = spawn(&mut game, 7, 0, "hero", "unit_subject");
        let other = spawn(&mut game, 4, 2, faction, "unit_subject");
        begin(&mut game, hero, &[]);
        if asleep {
            sleep(&mut game, hero);
        }
        game.take_script_report();
        act(&mut game, other, set_door(true));
        assert_eq!(told(&mut game, hero), [""; 0], "asleep: {asleep}");
    }
}

#[test]
fn footsteps_are_told_once_until_a_quiet_spell_passes() {
    // Beyond the wall the guard paces between (4, 1) and (4, 2); the hero
    // hears it through the closed door only when it is near enough, so the
    // gap at (5, 1) stands open and the hero waits out of sight.
    let mut game = room(true, 1, None);
    let hero = spawn(&mut game, 6, 3, "hero", "unit_subject");
    let guard = spawn(&mut game, 4, 0, "guard", "large");
    begin(&mut game, hero, &[]);
    game.take_script_report();
    let step = |game: &mut Game, direction| {
        act(game, guard, Action::Move(direction));
        told(game, hero)
    };
    let line = ["You hear footsteps to the north."];
    assert_eq!(step(&mut game, Direction::South), line);
    assert_eq!(step(&mut game, Direction::North), [""; 0], "still pacing");
    assert_eq!(step(&mut game, Direction::South), [""; 0], "still pacing");
    // The spell's clock runs from the last renewal, never past the limit.
    assert!(game.tick < 2 * QUIET_TICKS);
    game.tick += QUIET_TICKS;
    act(&mut game, guard, Action::Move(Direction::North));
    game.take_script_report();
    game.tick += QUIET_TICKS;
    assert_eq!(
        step(&mut game, Direction::South),
        line,
        "after a quiet spell"
    );
}

#[test]
fn a_fresh_fight_is_told_over_footsteps_but_its_later_blows_are_not() {
    let mut game = room(true, 1, None);
    let hero = spawn(&mut game, 6, 3, "hero", "unit_subject");
    let guard = spawn(&mut game, 4, 0, "guard", "large");
    let prey = spawn(&mut game, 3, 1, "neutral", "unit_subject");
    begin(&mut game, hero, &[]);
    game.take_script_report();
    act(&mut game, guard, Action::Move(Direction::South));
    assert_eq!(told(&mut game, hero), ["You hear footsteps to the north."]);
    blow(&mut game, guard, prey);
    assert_eq!(told(&mut game, hero), ["You hear fighting to the north."]);
    blow(&mut game, prey, guard);
    assert_eq!(told(&mut game, hero), [""; 0]);
}

#[test]
fn a_real_attack_is_heard_and_a_seen_or_own_fight_is_not() {
    // The hero hears the guard strike beyond the wall.
    let mut game = room(true, 1, None);
    let hero = spawn(&mut game, 6, 3, "hero", "unit_subject");
    let guard = spawn(&mut game, 4, 1, "guard", "unit_subject");
    spawn(&mut game, 3, 1, "hero", "unit_subject");
    begin(&mut game, hero, &[guard]);
    game.take_script_report();
    ai_turn(&mut game, guard);
    let lines = told(&mut game, hero);
    assert!(
        lines.contains(&"You hear fighting to the north.".to_owned()),
        "{lines:?}"
    );

    // Struck in the open, it is told nothing: it is a party to the fight.
    let mut game = room(false, 0, None);
    let hero = spawn(&mut game, 2, 2, "hero", "unit_subject");
    let guard = spawn(&mut game, 3, 2, "guard", "unit_subject");
    begin(&mut game, hero, &[guard]);
    game.take_script_report();
    ai_turn(&mut game, guard);
    assert!(told(&mut game, hero)
        .iter()
        .all(|line| !line.starts_with("You hear")));
}
