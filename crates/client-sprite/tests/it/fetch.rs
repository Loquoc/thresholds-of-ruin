//! Selecting a remote item is one journey followed by at most one exact pickup.
use tor_client_3d_model::{self as model, Cmd, View};
use tor_client_common::{test_support, ClientState, Palette};
use tor_protocol::{GroundItemView, ItemTarget, Position, Snapshot};
use tor_sprite::{
    canvas::{Canvas, Picture},
    game::{Action, Effect, Game, Page, Refusal},
    ui::Frame,
};

fn picture(distance: i32, count: u8) -> View {
    let mut o = test_support::observation();
    o.visible_actors.clear();
    for x in 0..=distance {
        o.visible_cells.push(
            serde_json::from_value(serde_json::json!({
                "key": format!("cell{x}"), "position":{"x":x,"y":0,"z":0}, "lit":true
            }))
            .unwrap(),
        );
    }
    let torch = test_support::portable_light_observation(false)
        .inventory
        .remove(0);
    for i in 1..=count {
        let mut item = torch.clone();
        item.id = ItemTarget::from_digest([i; 32]);
        item.quantity = u64::from(i);
        o.ground_items.push(GroundItemView {
            item,
            reachable: distance == 0,
            supply_reachable: false,
            position: Position {
                x: distance,
                y: 0,
                z: 0,
            },
            presentation: None,
        });
    }
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
        "context":{"stream":"fetch","epoch":"0"}, "actor":o.actor,
        "branch":"test","cursor":{"sequence":"0","tick":"0"},
        "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
        "state":{"snapshot":"start","wizard_game":false,"revision":"0","observation":o}
    }))
    .unwrap();
    model::view(
        &ClientState::from_snapshot(snapshot).unwrap(),
        &Palette::default(),
    )
}

fn game(distance: i32, count: u8) -> (Game, Position) {
    let v = picture(distance, count);
    let mut g = Game {
        ready: true,
        ..Game::default()
    };
    let at = v.items[0].position;
    g.receive(Box::new(v), 0);
    (g, at)
}

fn panel(g: &mut Game) -> Frame {
    let mut frame = Frame::default();
    frame.draw(g, &mut Canvas::new(1050, 640), &Picture::title(), 5);
    frame
}

#[test]
fn unreachable_adjacent_item_uses_a_journey_even_one_square_away() {
    let (mut g, at) = game(1, 1);
    let Effect::Send(input) = g.act(Action::Cell(at, false), 1) else {
        panic!("expected to set off for the torch")
    };
    assert!(matches!(input.command, Cmd::Travel(ref key) if key == "cell1"));
}

#[test]
fn distant_pile_opens_an_item_choice_without_spending_a_turn() {
    let (mut g, at) = game(3, 2);
    assert!(matches!(g.act(Action::Cell(at, false), 1), Effect::None));
    assert!(g.ready);
    let frame = panel(&mut g);
    let choices: Vec<_> = frame
        .buttons
        .iter()
        .filter(|b| b.label.starts_with("Fetch "))
        .collect();
    assert_eq!(choices.len(), 2);
    assert_ne!(choices[0].action, choices[1].action);
    assert!(matches!(g.act(Action::Back, 6), Effect::None));
    assert!(matches!(g.finish_input(7), Effect::None));
}

#[test]
fn looking_at_a_distant_stack_offers_the_complete_fetch_intention() {
    let (mut g, at) = game(3, 1);
    assert!(matches!(g.act(Action::Cell(at, true), 1), Effect::None));
    assert_eq!(g.page, Page::Inspect(at));
    let frame = panel(&mut g);
    let fetch = frame
        .buttons
        .iter()
        .find(|b| b.label.starts_with("Fetch "))
        .expect("offer to fetch the selected item");
    let (x, y) = fetch.rect.center();
    let choice = frame.hit(&g, x, y, false).unwrap();
    let Effect::Send(input) = g.act(choice, 10) else {
        panic!("fetch starts a journey")
    };
    assert!(matches!(input.command, Cmd::Travel(ref key) if key == "cell3"));
}

use tor_protocol::{EntryId, SnapshotId, TravelPhase, TravelStatus};

fn receipt() -> EntryId {
    EntryId("walk".into())
}

fn arrival(view: &View) -> View {
    let mut v = view.clone();
    v.visible.retain(|cell| cell.key == "cell3");
    v.visible[0].position = v.feet;
    for item in &mut v.items {
        item.position = v.feet;
        item.reachable = true;
    }
    v.shown.snapshot = SnapshotId("arrived".into());
    v.shown.cursor.sequence = 10;
    v.shown.input.readiness_revision += 1;
    v.shown.revision = 1;
    v.revision = 1;
    v.picture_sequence = 8;
    v.travel = Some(TravelStatus {
        id: receipt(),
        destination: "cell3".into(),
        completed_steps: 3,
        phase: TravelPhase::Arrived,
    });
    v
}

fn depart() -> (Game, View) {
    let (mut g, at) = game(3, 1);
    let v = arrival(g.view.as_ref().unwrap());
    assert!(matches!(g.act(Action::Cell(at, false), 2), Effect::Send(_)));
    assert!(!g.ready && g.fetch.is_some());
    (g, v)
}

#[test]
fn a_save_warning_alone_neither_cancels_nor_authorizes_a_pickup() {
    let (mut g, arrived) = depart();
    let chosen = arrived.items[0].id;
    g.storage_warning(
        "Saving is behind schedule; recent play may be lost if the server stops.",
        5,
    );
    assert!(!g.ready && g.fetch.is_some());
    assert_eq!(g.banner(6), Some("Still saving. Keep the game open."));
    assert!(matches!(g.act(Action::Dismiss, 6), Effect::None));
    assert!(g.banner(6).is_none() && !g.ready && g.fetch.is_some());
    g.journey_delayed();
    assert_eq!(
        g.banner(7),
        Some("Waiting for your walk. Menu cancels pickup.")
    );
    g.receive(Box::new(arrived), 10);
    assert!(!g.ready && g.fetch.is_some());
    let Effect::Send(input) = g.finish_arrival(receipt(), 11) else {
        panic!("confirmed arrival should still fetch the chosen item");
    };
    assert!(matches!(input.command, Cmd::Take(id) if id == chosen));
    assert!(matches!(g.finish_arrival(receipt(), 12), Effect::None));
}

#[test]
fn a_save_refusal_cancels_the_pickup_even_when_a_later_picture_shows_the_destination() {
    let (mut g, arrived) = depart();
    g.journey_delayed();
    g.action_refused(Refusal::Saving, 10);
    assert!(g.fetch.is_none() && !g.ready);
    assert!(matches!(g.finish_input(11), Effect::None));
    assert_eq!(
        g.banner(12),
        Some("Still saving. That action didn't start.")
    );
    g.receive(Box::new(arrived), 13);
    assert!(matches!(g.finish_arrival(receipt(), 14), Effect::None));
    assert!(g.ready && g.fetch.is_none());
}

#[test]
fn a_map_walk_to_an_item_does_not_request_a_pickup_on_arrival() {
    let (mut g, at) = game(3, 1);
    g.open(Page::Map);
    let map = panel(&mut g);
    let (x, y) = map.lens.unwrap().1.pixel(at);
    let inspect = map.hit(&g, x, y, false).unwrap();
    assert!(matches!(g.act(inspect, 6), Effect::None));
    assert_eq!(g.page, Page::Inspect(at));
    let sheet = panel(&mut g);
    assert!(sheet.buttons.iter().any(|b| b.label.starts_with("Fetch ")));
    let (x, y) = sheet
        .buttons
        .iter()
        .find(|b| b.label == "Go here")
        .expect("offer to walk without fetching")
        .rect
        .center();
    let walk = sheet.hit(&g, x, y, false).unwrap();
    let before = g.view.as_ref().unwrap();
    let arrived = arrival(before);
    let shown = before.shown.clone();
    let Effect::Send(input) = g.act(walk.clone(), 7) else {
        panic!("walk to the item")
    };
    assert_eq!(input.shown, shown);
    assert!(matches!(input.command, Cmd::Travel(ref key) if key == "cell3"));
    assert!(!g.ready && g.fetch.is_none());
    g.receive(Box::new(arrived), 8);
    assert!(matches!(g.finish_arrival(receipt(), 9), Effect::None));
    assert!(g.ready && g.fetch.is_none() && g.notice.is_none());
    assert!(g.view.as_ref().unwrap().items[0].reachable);

    // A stale button must neither dispatch a journey nor silently become Take.
    assert!(matches!(g.act(walk.clone(), 10), Effect::None));
    let (mut blocked, _) = game(3, 1);
    blocked.open(Page::Inspect(at));
    blocked
        .view
        .as_mut()
        .unwrap()
        .visible
        .iter_mut()
        .find(|c| c.position == at)
        .unwrap()
        .trap = Some(trap());
    assert!(!panel(&mut blocked)
        .buttons
        .iter()
        .any(|b| b.label == "Go here"));
    assert!(matches!(blocked.act(walk, 11), Effect::None));
    assert!(blocked.ready && blocked.fetch.is_none());
}

#[test]
fn a_hazard_before_the_picture_never_restarts_a_fetch_and_explains_the_stop() {
    for reappears in [true, false] {
        let (mut g, mut final_picture) = depart();
        let mut early = g.view.as_deref().unwrap().clone();
        early.travel = final_picture.travel.clone();
        early.travel.as_mut().unwrap().phase = TravelPhase::Hazard;
        early.picture_current = false;
        g.receive(Box::new(early), 5);
        if reappears {
            let mut creature = final_picture.actors[0].clone();
            creature.id = tor_protocol::ActorTarget::from_digest([99; 32]);
            creature.is_self = false;
            final_picture.actors.push(creature);
            final_picture.travel.as_mut().unwrap().phase = TravelPhase::Hazard;
        }
        g.receive(Box::new(final_picture), 6);
        if reappears {
            assert!(matches!(g.finish_input(7), Effect::None));
            assert_eq!(
                g.banner(7),
                Some("A creature comes into view. Pickup cancelled.")
            );
        } else {
            assert!(matches!(g.finish_arrival(receipt(), 7), Effect::None));
            assert_eq!(g.banner(7), Some("Danger ahead. Pickup cancelled."));
        }
        assert!(g.ready && g.fetch.is_none());
    }
}

#[test]
fn interruptions_explain_the_uncollected_item_without_persisting_across_characters() {
    for (case, message) in [
        (0, Some("You were hurt. Pickup cancelled.")),
        (1, Some("A creature comes into view. Pickup cancelled.")),
        (2, Some("Your path is blocked. Pickup cancelled.")),
        (3, None),
        (4, Some("You stopped without picking it up.")),
    ] {
        let (mut g, mut arrived) = depart();
        match case {
            0 => arrived.hp.as_mut().unwrap().0 -= 1,
            1 => {
                let mut creature = arrived.actors[0].clone();
                creature.id = tor_protocol::ActorTarget::from_digest([99; 32]);
                creature.is_self = false;
                arrived.actors.push(creature);
            }
            2 => arrived.travel.as_mut().unwrap().phase = TravelPhase::Blocked,
            3 => arrived.branch = tor_protocol::BranchId("elsewhere".into()),
            _ => {}
        }
        g.receive(Box::new(arrived), 8);
        assert!(matches!(g.finish_input(9), Effect::None));
        assert_eq!(g.notice.as_ref().map(|x| x.0.as_str()), message);
        assert!(g.fetch.is_none() && g.ready);
    }
}

#[test]
fn pick_the_selected_stack_once_on_a_new_picture_even_if_the_pile_reorders() {
    let (mut g, at) = game(3, 2);
    let mut arrived = arrival(g.view.as_ref().unwrap());
    let second = arrived.items[1].id;
    arrived.items.reverse();
    let shown = arrived.shown.clone();
    assert!(matches!(g.act(Action::Cell(at, false), 2), Effect::None));
    let frame = panel(&mut g);
    let (x, y) = frame
        .buttons
        .iter()
        .find(|b| b.action == Action::Fetch(at, second))
        .unwrap()
        .rect
        .center();
    let choice = frame.hit(&g, x, y, false).unwrap();
    let Effect::Send(input) = g.act(choice, 4) else {
        panic!("walk to the selected stack")
    };
    assert!(matches!(input.command, Cmd::Travel(ref key) if key == "cell3"));
    let mut walking = g.view.as_deref().unwrap().clone();
    walking.can_act = false;
    walking.picture_current = false;
    walking.travel = arrived.travel.clone();
    walking.travel.as_mut().unwrap().phase = TravelPhase::Active;
    g.receive(Box::new(walking), 6);
    let step = g.view.as_ref().unwrap();
    assert_eq!(g.fetch.as_ref().unwrap().target(step).unwrap().id, second);
    g.receive(Box::new(arrived), 9);
    assert!(!g.ready && g.fetch.is_some());
    let Effect::Send(input) = g.finish_arrival(receipt(), 11) else {
        panic!("pick up the second torch")
    };
    assert_eq!(input.shown, shown);
    assert!(matches!(input.command, Cmd::Take(target) if target == second));
    assert!(!g.ready && g.fetch.is_none());
    assert!(matches!(g.finish_input(12), Effect::None));
    assert!(matches!(g.finish_arrival(receipt(), 13), Effect::None));
}

#[test]
fn a_delayed_fetch_remembers_only_the_selected_item_and_still_allows_cancellation() {
    for cancel in [false, true] {
        let (mut g, v) = depart();
        let selected = v.items[0].id;
        // A second tap can arrive before the first step has been painted.
        // It must neither submit a duplicate nor silently cancel the pickup.
        let point = g.view.as_ref().unwrap().items[0].position;
        assert!(matches!(g.act(Action::Cell(point, false), 3), Effect::None));
        assert!(!g.ready && g.fetch.is_some());
        g.journey_delayed();
        assert!(matches!(
            g.act(Action::Cell(point, false), 4001),
            Effect::None
        ));
        assert!(!g.ready && g.fetch.is_some());
        assert_eq!(
            g.banner(4000),
            Some("Waiting for your walk. Menu cancels pickup.")
        );
        if cancel {
            assert!(matches!(g.act(Action::Back, 4010), Effect::None));
            assert_eq!(g.page, Page::Pause);
            assert!(g.banner(4011).is_none());
            assert!(matches!(g.act(Action::Back, 4020), Effect::None));
            assert_eq!(g.page, Page::Field);
            assert!(g.fetch.is_none());
            assert_eq!(g.banner(4021), Some("Waiting for your walk to finish."));
        }
        g.journey_delayed();
        g.receive(Box::new(v), 7100);
        assert!(!g.ready);
        let next = g.finish_arrival(receipt(), 7200);
        assert!(g.banner(7201).is_none() && g.fetch.is_none());
        if cancel {
            assert!(g.ready && matches!(next, Effect::None));
        } else {
            let Effect::Send(input) = next else {
                panic!("the accepted journey must still collect the selected stack")
            };
            assert!(matches!(input.command, Cmd::Take(item) if item == selected));
            assert!(!g.ready);
            assert!(matches!(g.finish_input(7300), Effect::None));
        }
        assert!(matches!(g.finish_arrival(receipt(), 7400), Effect::None));
    }
}

#[test]
fn readiness_alone_cancellation_and_other_journeys_never_collect_an_item() {
    for case in 0..4 {
        let (mut g, v) = depart();
        match case {
            0 => {
                assert!(matches!(g.act(Action::Back, 4), Effect::None));
                g.open(Page::Field);
            }
            1 => {
                g.receive(Box::new(v.clone()), 5);
                assert!(matches!(g.finish_input(6), Effect::None));
            }
            2 => {
                g.receive(Box::new(v.clone()), 5);
                assert!(matches!(
                    g.finish_arrival(EntryId("different".into()), 6),
                    Effect::None
                ));
            }
            _ => {
                let mut hurt = v.clone();
                hurt.hp.as_mut().unwrap().0 -= 1;
                g.receive(Box::new(hurt), 5);
            }
        }
        g.receive(Box::new(v), 9);
        assert!(matches!(g.finish_arrival(receipt(), 10), Effect::None));
        assert!(g.ready && g.fetch.is_none());
    }
}

#[test]
fn no_substitution_retry_or_unconfirmed_pickup() {
    let cases: &[fn(&mut View)] = &[
        |v| v.items.clear(),
        |v| v.items[0].id = ItemTarget::from_digest([8; 32]),
        |v| v.items[0].reachable = false,
        |v| v.items[0].position.y += 1,
        |v| v.visible[0].key = "elsewhere".into(),
        |v| v.visible.clear(),
        |v| v.visible[0].wall = true,
        |v| v.visible[0].trap = Some(trap()),
        |v| v.travel = None,
        |v| v.travel.as_mut().unwrap().destination = "elsewhere".into(),
        |v| v.travel.as_mut().unwrap().completed_steps = 0,
        |v| v.travel.as_mut().unwrap().phase = TravelPhase::Hazard,
        |v| v.travel.as_mut().unwrap().phase = TravelPhase::Active,
        |v| v.picture_sequence = 0,
        |v| v.picture_current = false,
        |v| v.has_control = false,
        |v| v.can_act = false,
        |v| v.hud.dead = true,
        |v| {
            v.hud.victorious = true;
            v.hud.terminal = true;
        },
        |v| v.identify = Some(vec![]),
        |v| v.context.epoch += 1,
        |v| v.branch.0 = "other".into(),
        |v| v.shown.actor.0 += 1,
    ];
    for (case, damage) in cases.iter().enumerate() {
        let (mut g, v) = depart();
        let mut invalid = v.clone();
        damage(&mut invalid);
        g.receive(Box::new(invalid), 5);
        assert!(
            matches!(g.finish_arrival(receipt(), 8), Effect::None),
            "case {case}"
        );
        assert!(g.ready && g.fetch.is_none());
        g.receive(Box::new(v), 9);
        assert!(matches!(g.finish_arrival(receipt(), 10), Effect::None));
    }
}

#[test]
fn a_prior_arrival_does_not_authorize_this_walk() {
    let (mut g, at) = game(3, 1);
    let v = arrival(g.view.as_ref().unwrap());
    g.view.as_mut().unwrap().travel = v.travel.clone();
    assert!(matches!(g.act(Action::Cell(at, false), 2), Effect::Send(_)));
    g.receive(Box::new(v), 5);
    assert!(matches!(g.finish_arrival(receipt(), 8), Effect::None));
    assert!(g.ready && g.fetch.is_none());
}

#[test]
fn walking_to_empty_ground_does_not_collect_an_item_that_appears_there() {
    let (mut g, at) = game(3, 1);
    let v = arrival(g.view.as_ref().unwrap());
    g.view.as_mut().unwrap().items.clear();
    assert!(matches!(g.act(Action::Cell(at, false), 2), Effect::Send(_)));
    assert!(g.fetch.is_none());
    g.receive(Box::new(v), 5);
    assert!(matches!(g.finish_arrival(receipt(), 8), Effect::None));
    assert!(g.ready);
}

fn trap() -> tor_protocol::TrapView {
    tor_protocol::TrapView {
        id: tor_protocol::TrapTarget::from_digest([37; 32]),
        family: None,
        reachable: false,
    }
}

#[test]
fn one_tap_on_a_visible_stack_but_never_a_known_trap() {
    let (mut g, v) = depart();
    let selected = v.items[0].id;
    g.receive(Box::new(v), 6);
    let Effect::Send(input) = g.finish_arrival(receipt(), 8) else {
        panic!("single tap should collect the torch")
    };
    assert!(matches!(input.command, Cmd::Take(item) if item == selected));
    let (mut g, at) = game(3, 1);
    let cell = g
        .view
        .as_mut()
        .unwrap()
        .visible
        .iter_mut()
        .find(|c| c.position == at)
        .unwrap();
    cell.trap = Some(trap());
    assert!(matches!(g.act(Action::Cell(at, false), 2), Effect::None));
    assert!(g.ready && g.fetch.is_none());
    assert!(!panel(&mut g)
        .buttons
        .iter()
        .any(|b| matches!(b.action, Action::Fetch(..))));
}

#[test]
fn touching_here_still_takes_an_item_directly() {
    let (mut g, at) = game(0, 1);
    let selected = g.view.as_ref().unwrap().items[0].id;
    let Effect::Send(input) = g.act(Action::Cell(at, false), 2) else {
        panic!("reachable item")
    };
    assert!(matches!(input.command, Cmd::Take(item) if item == selected));
    assert!(g.fetch.is_none());
}
