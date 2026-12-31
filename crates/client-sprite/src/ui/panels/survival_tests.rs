//! Exercise the same character, escape and combat choices on both layouts.
use super::*;
use crate::tests::observed_view;
use tor_client_common::{test_support, ClientState, Palette};
use tor_protocol::{
    ConditionPhase, ContentRef, EffectAppearance, EffectCue, HoldTarget, LinkedHold,
    PersonalCondition, ResourceView, SequenceView, StreamContext, StreamId,
};

fn words(sheet: &Sheet) -> String {
    sheet
        .rows
        .iter()
        .map(|r| format!("{} {}", r.name, r.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn owner_conditions_healing_and_restoration_are_distinct_from_nearby_effects() {
    let mut o = test_support::observation();
    let combat = o.combat.as_mut().unwrap();
    combat.hp = 8;
    let stats = combat.own_stats.as_mut().unwrap();
    stats.health_recovery.elapsed_ticks = 75;
    stats.restorable_losses.attributes.strength = 1;
    stats.restorable_losses.maximum_health = 1;
    stats.resources.push(ResourceView {
        resource: ContentRef {
            id: "mana".into(),
            name: "Mana".into(),
        },
        balance: 8,
        maximum: 12,
        available: 5,
        reserved: 3,
    });
    for (id, name, phase, remaining_ticks) in [
        ("hidden_a", "Confusion", ConditionPhase::Active, None),
        ("hidden_b", "Chill", ConditionPhase::Protection, Some(18)),
    ] {
        stats.conditions.push(PersonalCondition {
            condition: ContentRef {
                id: id.into(),
                name: name.into(),
            },
            phase,
            remaining_ticks,
            appearance: EffectAppearance::StatusIndicator,
            cue: EffectCue::Status,
            bear_trap: false,
        });
    }
    let v = observed_view(o.clone());
    assert!(v.public_effects.is_empty());
    let text = words(&hero(&v));
    for fact in [
        "Confusion",
        "until removed",
        "Protected against Chill",
        "18 active moments",
        "Strength 1, maximum health 1",
        "5 available",
        "3 reserved",
        "75 / 1200",
        "Physical 12",
        "Cognitive 12",
        "Spiritual 12",
    ] {
        assert!(text.contains(fact), "Missing {fact} in {text}");
    }
    assert!(!text.contains("hidden_"));
    let stats = o.combat.as_mut().unwrap().own_stats.as_mut().unwrap();
    stats.health_recovery.stopped = true;
    stats.conditions.clear();
    stats.restorable_losses = test_support::stats().restorable_losses;
    let restored = words(&hero(&observed_view(o.clone())));
    assert!(restored.contains("Healing stopped"), "{restored}");
    assert!(!restored.contains("Confusion") && !restored.contains("Restorable"));
    o.combat.as_mut().unwrap().own_stats = None;
    let withheld = words(&hero(&observed_view(o)));
    assert!(
        !withheld.contains("Healing")
            && !withheld.contains("Defense")
            && !withheld.contains("Mana")
    );
}

fn playing(v: View, touch: bool) -> Game {
    let mut g = Game {
        touch,
        ..Game::default()
    };
    g.receive(Box::new(v), 0);
    assert!(matches!(g.finish_input(1), Effect::None));
    g
}

fn presented(g: &mut Game) -> Frame {
    let mut frame = Frame::default();
    frame.draw(g, &mut Canvas::new(960, 580), &Picture::title(), 1);
    frame
}

#[test]
fn ambiguous_escape_asks_before_charging_and_keeps_the_selected_offer() {
    let mut o = test_support::observation();
    let first = HoldTarget::from_digest([1; 32]);
    let second = HoldTarget::from_digest([2; 32]);
    o.linked_holds = vec![
        LinkedHold {
            target: first,
            holder: None,
        },
        LinkedHold {
            target: second,
            holder: None,
        },
    ];
    for touch in [false, true] {
        let mut g = playing(observed_view(o.clone()), touch);
        let frame = presented(&mut g);
        let escape = frame
            .buttons
            .iter()
            .find(|b| b.label.starts_with("Escape"))
            .unwrap();
        assert!(
            matches!(g.act(escape.action.clone(), 2), Effect::None),
            "opening the choice must not struggle against the first holder"
        );
        let picker = presented(&mut g);
        let offers: Vec<_> = picker
            .buttons
            .iter()
            .filter(|b| matches!(b.action, Action::Escape(_)))
            .collect();
        assert_eq!(offers.len(), 2);
        assert_ne!(offers[0].label, offers[1].label);
        assert!(offers
            .iter()
            .all(|b| b.label.contains("Unseen holder") && !b.label.contains("h_")));
        let selected = offers[1].action.clone();
        assert_eq!(selected, Action::Escape(second));
        let Effect::Send(input) = g.act(selected.clone(), 3) else {
            panic!("no escape sent")
        };
        assert!(matches!(input.command, model::Cmd::Escape(id) if id == second));

        let mut one = o.clone();
        one.linked_holds.pop();
        let mut g = playing(observed_view(one), touch);
        assert!(
            matches!(g.act(selected, 4), Effect::None),
            "a stale tap must not switch targets"
        );
        let frame = presented(&mut g);
        let escape = frame.buttons.iter().find(|b| b.label == "Escape").unwrap();
        assert_eq!(escape.action, Action::Escape(first));
    }
}

fn interrupted(permitted: bool) -> (Game, ClientState) {
    let mut o = test_support::observation();
    let c = o.combat.as_mut().unwrap();
    c.preparation_remaining = Some(50);
    c.sequence = Some(SequenceView {
        completed: 1,
        total: 3,
        next_strike_remaining: 50,
        cancel_recovery_remaining: 250,
    });
    let cancel = if permitted { vec!["attack"] } else { vec![] };
    let state = ClientState::from_snapshot(serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":false,"resume":["attack"],"cancel":cancel},
        "context":StreamContext{stream:StreamId("strikes".into()),epoch:0},
        "actor":o.actor,"branch":"play","cursor":{"sequence":"0","tick":o.tick.to_string()},
        "has_control":true,"history":{"entries":[],"older_before":null},
        "intentions":[{"actor":o.actor,"branch":"play","phase":"paused","intention":"attack","entry_id":"begin"}],
        "state":{"snapshot":"restore","wizard_game":false,"revision":"0","observation":o}
    })).unwrap()).unwrap();
    let g = playing(model::view(&state, &Palette::default()), true);
    (g, state)
}

#[test]
fn a_paused_attack_names_the_next_strike_and_the_time_owed_when_breaking_away() {
    let (mut g, state) = interrupted(true);
    let v = g.view.as_deref().unwrap();
    assert!(v.can_resume && v.can_cancel && state.can_cancel_sequence());
    let text = words(&actions(v, &Loadout::default()));
    for fact in ["1 of 3", "50 moments", "250 moments", "Break away"] {
        assert!(text.contains(fact), "Missing {fact} in {text}");
    }
    assert!(matches!(
        g.act(Action::Open(Page::Actions), 2),
        Effect::None
    ));
    let frame = presented(&mut g);
    let choose = frame
        .buttons
        .iter()
        .find(|b| b.label == "Break away")
        .unwrap()
        .action
        .clone();
    assert!(matches!(g.act(choose.clone(), 3), Effect::None));
    assert!(g.aim.is_some() && g.ready);
    assert!(matches!(g.act(Action::Back, 4), Effect::None));
    assert!(g.aim.is_none() && g.ready);
    g.act(Action::Open(Page::Actions), 5);
    g.act(choose.clone(), 6);
    let mut frame = presented(&mut g);
    let step = frame.key(&mut g, KeyCode::KeyY).unwrap();
    let Effect::Send(input) = g.act(step, 7) else {
        panic!("no breakaway")
    };
    let sent = model::request_from(&state, &input.shown, input.command).unwrap();
    assert_eq!(
        Some(sent),
        state.cancel_intention_with_step_request(Direction::NorthWest)
    );

    let (mut denied, state) = interrupted(false);
    assert!(!state.can_cancel_sequence());
    denied.act(Action::Open(Page::Actions), 2);
    assert!(!words(&content(&denied)).contains("Break away"));
    assert!(matches!(denied.act(choose, 3), Effect::None));
    assert!(denied.aim.is_none());
}

#[test]
fn a_breakaway_tap_needs_an_adjacent_tile_and_current_permission() {
    let (mut g, state) = interrupted(true);
    let selection = Action::BreakAway;
    g.act(Action::Open(Page::Actions), 2);
    g.act(selection, 3);
    let here = g.view.as_ref().unwrap().feet;
    assert!(matches!(g.act(Action::Cell(here, false), 4), Effect::None));
    assert!(g.aim.is_some() && g.ready);
    let mut v = *g.view.take().unwrap();
    let mut cell = crate::tests::cell(-1, -1);
    let destination = cell.position;
    v.visible.push(cell.clone());
    cell.position.x = -2;
    let too_far = cell.position;
    v.visible.push(cell);
    g.view = Some(Box::new(v));
    assert!(matches!(
        g.act(Action::Cell(too_far, false), 5),
        Effect::None
    ));
    let Effect::Send(input) = g.act(Action::Cell(destination, false), 6) else {
        panic!("no step")
    };
    let request = model::request_from(&state, &input.shown, input.command).unwrap();
    assert_eq!(
        Some(request),
        state.cancel_intention_with_step_request(Direction::NorthWest)
    );

    let (mut g, _) = interrupted(true);
    g.act(Action::Open(Page::Actions), 2);
    g.act(Action::BreakAway, 3);
    let (mut denied, _) = interrupted(false);
    g.receive(denied.view.take().unwrap(), 4);
    assert!(g.aim.is_none());
}

#[test]
fn spectators_can_read_disclosed_losses_without_being_offered_actions() {
    let mut o = test_support::observation();
    o.combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .restorable_losses
        .hit_dice = 1;
    o.linked_holds.push(LinkedHold {
        target: HoldTarget::from_digest([5; 32]),
        holder: None,
    });
    let mut v = observed_view(o);
    v.has_control = false;
    let sheet = hero(&v);
    let loss = sheet
        .rows
        .iter()
        .find(|r| r.name.contains("1 hit die"))
        .unwrap();
    assert!(loss.action.is_none());
    assert!(actions(&v, &Loadout::default())
        .rows
        .iter()
        .all(|r| r.action.is_none()));
    let mut g = playing(v, true);
    assert!(!presented(&mut g)
        .buttons
        .iter()
        .any(|b| b.label.starts_with("Escape")));
}

#[test]
fn a_queued_action_can_be_stopped_separately_from_the_attack() {
    use tor_protocol::{Command, EntryId, IntentionId, IntentionPhase, IntentionStatus, Request};
    let (_, state) = interrupted(true);
    let mut snap = state.reset_snapshot().unwrap();
    let queued = IntentionId("queued".into());
    snap.intentions.push(IntentionStatus {
        actor: snap.actor,
        branch: snap.branch.clone(),
        intention: queued.clone(),
        entry_id: EntryId("second".into()),
        phase: IntentionPhase::Queued,
    });
    snap.readiness.cancel.push(queued.clone());
    let state = ClientState::from_snapshot(snap).unwrap();
    let v = model::view(&state, &Palette::default());
    let sheet = actions(&v, &Loadout::default());
    assert!(!sheet.rows.iter().any(|r| r.action == Some(Action::Resume)));
    let stop = sheet
        .rows
        .iter()
        .find(|r| r.action == Some(Action::Cancel))
        .unwrap();
    assert_eq!(stop.name, "Stop queued action");
    let step = sheet
        .rows
        .iter()
        .find(|r| r.action == Some(Action::BreakAway))
        .unwrap();
    assert!(step.detail.contains("250 moments to recover"));
    assert!(matches!(
        model::request_from(&state,&v.shown,model::Cmd::Cancel),
        Ok(Request::Command{command:Command::CancelIntention{intention,step:None},..}) if intention == queued
    ));
    assert!(matches!(
        model::request_from(&state,&v.shown,model::Cmd::BreakAway(Direction::West)),
        Ok(Request::Command{command:Command::CancelIntention{intention,step:Some(Direction::West)},..}) if intention.0 == "attack"
    ));
}
