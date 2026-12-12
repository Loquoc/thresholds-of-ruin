//! Presentation follows exact-instance knowledge, not the live balance.
use super::*;
use crate::hallucination_clock::integration_tests::{
    dose, finish, fixture_condition, potion, start,
};
use crate::perception::contract_fixtures::{fixture_with, OWNER, SUBJECT};
use crate::rules::StrikeSource;
use crate::ItemSpec;

fn fixture() -> Game {
    fixture_with(&[], &[], |document, _, _| {
        document.conditions.push(fixture_condition());
        let mut checkless = document
            .abilities
            .iter()
            .find(|ability| ability.id.as_str() == "fixture_search")
            .unwrap()
            .clone();
        checkless.id = crate::content_ids::AbilityId::new("fixture_charge_projection").unwrap();
        let StrikeSource::Authored { strikes } = &mut checkless.strikes else {
            unreachable!()
        };
        strikes[0].on_success.clear();
        document.abilities.push(checkless);
    })
}

fn device(game: &mut Game, id: u64, charges: u16, owner: Option<ActorId>) -> ItemId {
    let mut spec = ItemSpec::ordinary(
        "item.test.charge-projection".parse().unwrap(),
        "plain wand".into(),
    );
    spec.concealed = true;
    spec.class = ItemClass::Wand;
    spec.device = Some(DeviceSpec {
        ability: crate::content_ids::AbilityId::new("fixture_charge_projection").unwrap(),
        initial_charges: ChargeRange {
            minimum: charges,
            maximum: charges,
        },
        discovery: ItemDiscovery::OnUse,
    });
    game.place_item_stack(id, game.actors[&OWNER].location, owner, 1, spec)
        .unwrap()
}

fn place_with_owner(game: &mut Game, item: ItemId, carried: bool) {
    let at = game.actors[&OWNER].location;
    let destination = if carried {
        ItemLocation::Carried(OWNER)
    } else {
        ItemLocation::Ground(at)
    };
    game.apply_transfer(item, item, 1, destination).unwrap();
}

#[test]
fn remembered_count_is_private_and_does_not_follow_an_unseen_balance_change() {
    let mut game = fixture();
    let known = device(&mut game, 30, 3, Some(OWNER));
    game.identify_starting_inventory(OWNER).unwrap();
    assert_eq!(
        game.observe(OWNER).unwrap().interactions.unwrap().inventory[0].charges,
        Some(3)
    );
    let twin = device(&mut game, 31, 3, None);
    place_with_owner(&mut game, known, false);
    let mut changed = game.clone();
    // Isolate projection from action payment: another actor's actual charge
    // usage is independently covered by the device authority tests.
    changed
        .items
        .edit(known, |item| item.charges = Some(2))
        .unwrap();
    assert_eq!(
        game.observe_map_shared_scene(OWNER).unwrap().0,
        changed.observe_map_shared_scene(OWNER).unwrap().0
    );
    for game in [&mut game, &mut changed] {
        let floor = game.observe(OWNER).unwrap();
        assert!(floor.ground_items.iter().any(|row| row.id == twin));
        assert_eq!(floor.remembered_charge_facts, vec![(known, 3)]);
        let other = game.observe(SUBJECT).unwrap();
        assert!(other.ground_items.iter().any(|row| row.id == known));
        assert!(other.remembered_charge_facts.is_empty());
        place_with_owner(game, known, true);
        let held = game.observe(OWNER).unwrap();
        assert!(held.inventory.iter().any(|row| row.id == known));
        assert_eq!(held.interactions.unwrap().inventory[0].charges, None);
        assert_eq!(held.remembered_charge_facts, vec![(known, 3)]);
    }
}

#[test]
fn remembered_zero_is_not_attached_to_a_hallucinated_floor_appearance() {
    let mut game = fixture();
    let known = device(&mut game, 30, 0, Some(OWNER));
    game.identify_starting_inventory(OWNER).unwrap();
    assert_eq!(
        game.observe(OWNER).unwrap().remembered_charge_facts,
        vec![(known, 0)]
    );
    place_with_owner(&mut game, known, false);
    assert_eq!(
        game.observe(OWNER).unwrap().remembered_charge_facts,
        vec![(known, 0)]
    );
    let drink = potion(&mut game, "item.test.charge-projection-dose", vec![dose()]);
    let due = start(&mut game, drink);
    finish(&mut game, due);
    let masked = game.observe(OWNER).unwrap();
    assert!(masked
        .ground_items
        .iter()
        .any(|row| row.id == known && row.presentation.is_some()));
    assert!(masked.remembered_charge_facts.is_empty());
}
