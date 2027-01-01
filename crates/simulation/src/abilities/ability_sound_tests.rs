//! An ability's authored sound as real uses of it make it: once a use, from
//! where its user stood, whether or not it struck anything.
use crate::content_ids::AbilityId;
use crate::scripting::HeardSound;
use crate::sound::tests::{author_sound, Ear};
use crate::{ActorId, Game};

use super::weapon_selection_tests::{finish_fixture_preparation, paid_throw_fixture, start_plan};

const USER: ActorId = ActorId(1);

/// Author `ability` as eight steps loud, and listen where its user stands.
fn listening(game: &mut Game, ability: &AbilityId) -> std::sync::Arc<Ear> {
    author_sound(game, ability, 8);
    Ear::at(game, game.actors[&USER].location)
}

fn heard(game: &mut Game, ear: &Ear) -> usize {
    let at = game.actors[&USER].location;
    let sounds = ear.heard(game, HeardSound::Ability);
    assert!(sounds.iter().all(|sound| *sound == (at, 8)), "{sounds:?}");
    sounds.len()
}

#[test]
fn a_sequence_sounds_once_at_its_first_strike() {
    let (mut game, _) = super::strike_tests::sequence_game_custom(&[0, 30], |_| {}, |_, _| {});
    let ability = game
        .preparation(USER)
        .unwrap()
        .plan
        .ability_id()
        .unwrap()
        .clone();
    let ear = listening(&mut game, &ability);
    finish_fixture_preparation(&mut game);
    assert!(game.preparation(USER).is_some(), "a second strike is due");
    assert_eq!(heard(&mut game, &ear), 1);
    finish_fixture_preparation(&mut game);
    assert!(game.preparation(USER).is_none());
    assert_eq!(heard(&mut game, &ear), 0);
}

#[test]
fn a_ray_sounds_whether_or_not_it_meets_a_body() {
    for emptied in [false, true] {
        let mut game = super::ray_tests::fixture_with(|_, _, _| {});
        let ability = AbilityId::new("fixture_ray").unwrap();
        let ear = listening(&mut game, &ability);
        if emptied {
            let wall = game.actors[&ActorId(2)].location;
            let away = tor_world::Location {
                region: tor_world::RegionId(2),
                ..wall
            };
            game.teleport(ActorId(2), away).unwrap();
        }
        let plan = super::ray_tests::plan(&game);
        start_plan(&mut game, &plan);
        assert_eq!(heard(&mut game, &ear), 0, "still preparing");
        finish_fixture_preparation(&mut game);
        assert!(game.preparation(USER).is_none());
        assert_eq!(heard(&mut game, &ear), 1, "emptied: {emptied}");
    }
}

#[test]
fn a_throw_sounds_when_it_is_released_and_not_when_a_curse_holds_it() {
    for cursed in [false, true] {
        let (mut game, plan, _) = paid_throw_fixture(cursed);
        let ability = plan.ability_id().unwrap().clone();
        let ear = listening(&mut game, &ability);
        start_plan(&mut game, &plan);
        finish_fixture_preparation(&mut game);
        assert_eq!(heard(&mut game, &ear), usize::from(!cursed), "{cursed}");
    }
}
