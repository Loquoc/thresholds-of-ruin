//! Hoarding in the judgment arena: a greedy creature carries gold home,
//! leaves it lying there, and fights a foe near the hoard before going after
//! other gold. The hero is walled into the room's corner at (8, 0), out of
//! sight, unless a test places it elsewhere.
use super::tests::{arena_with_rules, raised, Arena};
use crate::ai::hoard::HOARD_GUARD;
use crate::ai::AiProfile;
use crate::behavior::Disposition;
use crate::diagnostics::Tactic;
use crate::{test_creatures, Action, ActorId, CurrencyKind, Game, ItemLocation};
use tor_world::Location;

const CORNER: [(i32, i32); 3] = [(7, 0), (7, 1), (8, 1)];

/// A greedy, gold-collecting creature at `creature` whose home is `home`,
/// with the hero at `hero` and walls besides the corner's at `walls`.
fn hoarder(hoard: bool, hero: (i32, i32), creature: (i32, i32), home: (i32, i32)) -> Arena {
    let mut species = test_creatures::species();
    species.behavior.disposition = Disposition::Greedy;
    species.behavior.gold = true;
    species.behavior.hoard = hoard;
    let walls: Vec<_> = if hero == (8, 0) {
        CORNER.to_vec()
    } else {
        vec![]
    };
    let mut arena = arena_with_rules(
        species,
        test_creatures::ruleset(),
        true,
        &walls,
        &[],
        &[hero],
        &[creature],
    );
    let foe = arena.foes[0];
    arena
        .game
        .configure_ai(
            foe,
            AiProfile {
                gold: true,
                ..AiProfile::general()
            },
        )
        .unwrap();
    arena.game.actors.get_mut(&foe).unwrap().behavior.haunt.home = Some(raised(home.0, home.1));
    arena.game.refresh_navigation();
    arena
}

fn gold() -> crate::ItemSpec {
    let mut item =
        crate::ItemSpec::ordinary("item.test.gold-coin".parse().unwrap(), "gold coin".into());
    item.class = crate::ItemClass::Coin;
    item.stackable = true;
    item.currency = Some(CurrencyKind::Gold);
    item
}

fn gold_in(game: &Game, place: ItemLocation) -> u64 {
    game.items
        .at(place)
        .filter_map(|id| game.items.get(&id))
        .filter(|item| item.spec.currency == Some(CurrencyKind::Gold))
        .map(|item| item.quantity)
        .sum()
}

fn carried_gold(game: &Game, actor: ActorId) -> u64 {
    gold_in(game, ItemLocation::Carried(actor))
}

fn gold_at(game: &Game, at: Location) -> u64 {
    gold_in(game, ItemLocation::Ground(at))
}

/// Play turns until `creature` has taken one; the hero waits.
fn ai_turn(game: &mut Game, creature: ActorId) -> crate::ai::AiDecision {
    for _ in 0..40 {
        let next = game.next_actor().unwrap();
        if next == creature {
            let decision = game.choose_ai(next).unwrap();
            game.admit_ai_intention(next).unwrap();
            game.execute_next_intention().unwrap().outcome.unwrap();
            return decision;
        }
        game.act(next, Action::Wait).unwrap();
    }
    panic!("the creature never had a turn");
}

#[test]
fn a_hoarder_carries_gold_home_and_leaves_it_there() {
    let Arena { mut game, foes, .. } = hoarder(true, (8, 0), (5, 4), (1, 4));
    let foe = foes[0];
    game.place_item_stack(20, raised(5, 4), Some(foe), 7, gold())
        .unwrap();
    assert_eq!(carried_gold(&game, foe), 7);
    let mut drops = 0;
    for _ in 0..12 {
        if ai_turn(&mut game, foe).tactic == Some(Tactic::HoardDrop) {
            drops += 1;
        }
        if carried_gold(&game, foe) == 0 {
            break;
        }
    }
    assert_eq!(drops, 1);
    assert_eq!(game.actors[&foe].location, raised(1, 4));
    assert_eq!(gold_at(&game, raised(1, 4)), 7);
    // It leaves the hoard lying where it is.
    for _ in 0..4 {
        let decision = ai_turn(&mut game, foe);
        assert!(
            !matches!(decision.action, Action::Take { .. }),
            "{:?}",
            decision.action
        );
    }
    assert_eq!(gold_at(&game, raised(1, 4)), 7);
}

#[test]
fn a_creature_that_does_not_hoard_keeps_its_gold() {
    let Arena { mut game, foes, .. } = hoarder(false, (8, 0), (5, 4), (1, 4));
    let foe = foes[0];
    game.place_item_stack(20, raised(5, 4), Some(foe), 7, gold())
        .unwrap();
    for _ in 0..12 {
        assert_ne!(ai_turn(&mut game, foe).tactic, Some(Tactic::HoardDrop));
    }
    assert_eq!(carried_gold(&game, foe), 7);
}

#[test]
fn only_a_hoarder_leaves_gold_on_its_hoard_lying() {
    for (hoard, takes) in [(true, false), (false, true)] {
        let Arena { mut game, foes, .. } = hoarder(hoard, (8, 0), (1, 4), (1, 4));
        game.place_item_stack(20, raised(1, 4), None, 7, gold())
            .unwrap();
        let decision = game.choose_ai(foes[0]).unwrap();
        assert_eq!(
            matches!(decision.action, Action::Take { .. }),
            takes,
            "hoard {hoard}: {:?}",
            decision.action
        );
    }
}

#[test]
fn a_hoarder_fights_a_foe_near_its_hoard_before_other_gold() {
    // The hero stands three king moves from the hoard, within its guard and
    // not adjacent to the creature; gold lies in the far corner of the room.
    const { assert!(3 <= HOARD_GUARD) };
    for (hoard, fights) in [(true, true), (false, false)] {
        let Arena { mut game, foes, .. } = hoarder(hoard, (4, 4), (1, 4), (1, 4));
        game.place_item_stack(20, raised(1, 0), None, 7, gold())
            .unwrap();
        let decision = game.choose_ai(foes[0]).unwrap();
        assert_eq!(
            decision.behavior.engagement.is_some(),
            fights,
            "hoard {hoard}: {:?}",
            decision.action
        );
    }
}
