//! Local choices must never spend a turn, even when there is only one source.
use super::{cell, observed_view};
use crate::game::{Action, Effect, Game, Page};
use tor_client_3d_model::{AbilityTarget, Cmd, ProjectileStep};
use tor_client_common::test_support;
use tor_protocol::{
    AbilityAllyRange, AbilityReach, AbilitySupplyCost, AbilityTargetKind, GroundItemView,
    ItemClass, ItemTarget, ItemView, Observation, SupplyAccess, SupplyView,
};

pub(crate) fn aid() -> Observation {
    let mut o = test_support::observation();
    let mut aid = test_support::ability("bind_wounds");
    aid.target_kind = AbilityTargetKind::SelfOrAlly;
    aid.reach = AbilityReach::SelfOrAlly {
        range: AbilityAllyRange::Touch,
    };
    aid.supply_costs.push(AbilitySupplyCost {
        supply: "bandage".into(),
        name: "Bandage".into(),
        quantity: 1,
        access: SupplyAccess::CarriedOrGroundTouch,
    });
    o.combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities
        .push(aid);
    o.visible_cells = vec![cell(0, 0), cell(0, 1), cell(1, 0)];
    o.ground_items.push(GroundItemView {
        presentation: None,
        reachable: false,
        supply_reachable: true,
        position: cell(0, 1).position,
        item: ItemView {
            id: ItemTarget::from_digest([3; 32]),
            name: "clean bandage".into(),
            appearance: "bandage".into(),
            class: ItemClass::Misc,
            quantity: 1,
            identified: true,
            identity: "item.misc.fixture".parse().unwrap(),
            description: String::new(),
            corpse: None,
            asset: None,
            knowledge: Default::default(),
            known_currency: None,
            known_supply: Some(SupplyView {
                id: "bandage".into(),
                name: "Bandage".into(),
            }),
        },
    });
    o
}

pub(crate) fn choose_aid(o: Observation) -> Game {
    let mut g = Game {
        ready: true,
        ..Game::default()
    };
    g.receive(Box::new(observed_view(o)), 0);
    g.open(Page::Skills);
    assert!(matches!(
        g.act(Action::Ability("bind_wounds".into()), 1),
        Effect::None
    ));
    assert!(g.aim.is_some());
    g
}

#[test]
fn a_recovering_skill_cannot_start_targeting_or_request_supplies() {
    let mut v = observed_view(aid());
    let skill = v
        .abilities
        .iter_mut()
        .find(|a| a.id == "bind_wounds")
        .unwrap();
    skill.cooldown_remaining = 30;
    let mut g = Game {
        ready: true,
        ..Game::default()
    };
    g.receive(Box::new(v.clone()), 0);
    g.open(Page::Skills);
    assert!(matches!(
        g.act(Action::Ability("bind_wounds".into()), 1),
        Effect::None
    ));
    assert!(g.aim.is_none() && g.skill.is_none() && g.ready);
    assert_eq!(g.page, Page::Skills);
    assert_eq!(g.banner(2), Some("That skill needs time to recover."));
    assert_eq!(
        crate::controls::explanation("This ability is still cooling down."),
        "That skill needs time to recover."
    );

    let mut previous = choose_aid(aid());
    previous.receive(Box::new(v), 2);
    assert!(previous.aim.is_none() && previous.skill.is_none());
}

#[test]
fn aiming_first_aid_does_not_spend_a_turn_before_choosing_supplies() {
    let o = aid();
    let feet = o.position;
    let mut g = choose_aid(o);
    assert!(matches!(g.act(Action::Cell(feet, false), 2), Effect::None));
    assert!(g.ready && g.aim.is_none());
    assert_eq!(g.page, Page::Supplies);
}

pub(crate) fn aid_with_relation(allied: bool, hostile: bool) -> Observation {
    let mut o = aid();
    o.combat
        .as_mut()
        .unwrap()
        .actors
        .push(tor_protocol::CombatActorView {
            actor: o.visible_actors[0].id,
            hostile,
            allied,
            injury: tor_protocol::Injury::Healthy,
        });
    o
}

#[test]
fn the_touch_pad_can_choose_an_ally_below_an_ineligible_enemy() {
    use crate::{
        canvas::{Canvas, Picture},
        ui::Frame,
    };
    use tor_protocol::{ActorTarget, CombatActorView, Direction, Injury};
    let mut o = aid_with_relation(true, false);
    let ally = o.visible_actors[0].id;
    let mut upper = o.visible_actors[0].clone();
    upper.id = ActorTarget::from_digest([42; 32]);
    upper.position.z += 1;
    upper.name = "bat".into();
    let mut sky = cell(1, 0);
    sky.position = upper.position;
    sky.key = "upper".into();
    o.visible_cells.push(sky);
    o.combat.as_mut().unwrap().actors.push(CombatActorView {
        actor: upper.id,
        allied: false,
        hostile: true,
        injury: Injury::Healthy,
    });
    o.visible_actors.push(upper);
    let mut g = choose_aid(o);
    g.touch = true;
    let mut frame = Frame::default();
    let mut canvas = Canvas::new(960, 580);
    let title = Picture::title();
    g.act(Action::Step(Direction::East), 2);
    frame.draw(&mut g, &mut canvas, &title, 3);
    let button = frame
        .buttons
        .iter()
        .find(|b| b.label == "Choose")
        .expect("an eligible ally shares this column");
    let (x, y) = button.rect.center();
    let choose = frame.hit(&g, x, y, false).unwrap();
    assert!(matches!(g.act(choose, 4), Effect::None));
    assert!(g.skill.is_none() && g.aim.is_some() && g.ready);
    frame.draw(&mut g, &mut canvas, &title, 5);
    assert!(!frame.buttons.iter().any(|b| b.label.contains("Bat")));
    let select = frame
        .buttons
        .iter()
        .find(|b| b.label == "At your level · Sentinel")
        .unwrap()
        .action
        .clone();
    assert!(matches!(g.act(select, 6), Effect::None));
    assert_eq!(g.page, Page::Supplies);
    assert_eq!(g.skill.as_ref().unwrap().target, AbilityTarget::Actor(ally));
    assert!(g.ready);
}

#[test]
fn bind_wounds_refuses_hostile_neutral_and_unknown_then_accepts_self() {
    for o in [
        aid_with_relation(false, true),
        aid_with_relation(false, false),
        aid(),
    ] {
        let other = o.visible_actors[0].position;
        let feet = o.position;
        let own = o.self_target;
        let mut g = choose_aid(o);
        assert!(matches!(g.act(Action::Cell(other, false), 2), Effect::None));
        assert_eq!(g.page, Page::Field);
        assert!(g.aim.is_some() && g.skill.is_none() && g.ready);
        assert_eq!(
            g.notice.as_ref().map(|(line, _)| line.as_str()),
            Some("Choose yourself or an ally.")
        );
        assert!(matches!(g.act(Action::Cell(feet, false), 3), Effect::None));
        assert_eq!(g.page, Page::Supplies);
        assert!(g.notice.is_none() && g.aim.is_none() && g.ready);
        assert_eq!(g.skill.as_ref().unwrap().target, AbilityTarget::Actor(own));
    }
}

#[test]
fn bind_wounds_accepts_an_ally_but_discards_supplies_if_the_alliance_is_lost() {
    let o = aid_with_relation(true, false);
    let ally = &o.visible_actors[0];
    let (at, who) = (ally.position, ally.id);
    let item = o.ground_items[0].item.id;
    let mut g = choose_aid(o);
    assert!(matches!(g.act(Action::Cell(at, false), 2), Effect::None));
    assert_eq!(g.page, Page::Supplies);
    assert_eq!(g.skill.as_ref().unwrap().target, AbilityTarget::Actor(who));
    g.act(Action::ChooseSupply(item), 3);
    assert!(g.skill.as_ref().unwrap().selected(item));
    let hostile = observed_view(aid_with_relation(false, true));
    assert_eq!(hostile.shown, g.view.as_ref().unwrap().shown);
    g.receive(Box::new(hostile), 4);
    assert!(g.skill.is_none() && g.aim.is_none() && g.ready);
    assert_ne!(g.page, Page::Supplies);
    assert!(matches!(
        g.act(Action::UseSelectedSupplies, 5),
        Effect::None
    ));
}

#[test]
fn actor_only_skill_stays_in_aim_on_self_then_accepts_another_creature() {
    let mut o = aid_with_relation(false, true);
    let feet = o.position;
    let (at, foe) = (o.visible_actors[0].position, o.visible_actors[0].id);
    o.combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities
        .push(test_support::ability("spark"));
    let mut g = Game {
        ready: true,
        ..Game::default()
    };
    g.receive(Box::new(observed_view(o)), 0);
    g.open(Page::Skills);
    assert!(matches!(
        g.act(Action::Ability("spark".into()), 1),
        Effect::None
    ));
    assert!(matches!(g.act(Action::Cell(feet, false), 2), Effect::None));
    assert_eq!(g.page, Page::Field);
    assert!(g.aim.is_some() && g.skill.is_none() && g.ready);
    let Effect::Send(input) = g.act(Action::Cell(at, false), 3) else {
        panic!()
    };
    assert!(matches!(input.command,
        Cmd::Ability(id, AbilityTarget::Actor(target)) if id == "spark" && target == foe
    ));
    assert!(!g.ready && g.aim.is_none() && g.notice.is_none());
}

pub(crate) fn picker(o: Observation) -> Game {
    let feet = o.position;
    let mut g = choose_aid(o);
    assert!(matches!(g.act(Action::Cell(feet, false), 2), Effect::None));
    assert_eq!(g.page, Page::Supplies);
    g
}

#[test]
fn an_exact_ground_choice_requires_confirmation_and_never_becomes_auto_use() {
    let o = aid();
    let item = o.ground_items[0].item.id;
    let own = o.self_target;
    let mut g = picker(o);
    let shown = g.view.as_ref().unwrap().shown.clone();
    for a in [
        Action::Wait,
        Action::ChooseSupply(ItemTarget::from_digest([99; 32])),
        Action::UseSelectedSupplies,
        Action::ChooseSupply(item),
        Action::UsePackSupplies,
    ] {
        assert!(matches!(g.act(a, 3), Effect::None));
        assert!(g.ready);
    }
    let Effect::Send(input) = g.act(Action::UseSelectedSupplies, 4) else {
        panic!()
    };
    assert_eq!(input.shown, shown);
    assert!(matches!(input.command,
        Cmd::AbilityWithSupplies(id, AbilityTarget::Actor(target), items)
        if id == "bind_wounds" && target == own && items == [item]
    ));
    assert!(!g.ready && g.skill.is_none() && g.page == Page::Field);
    g.ready = true;
    assert!(matches!(
        g.act(Action::UseSelectedSupplies, 5),
        Effect::None
    ));
}

#[test]
fn backing_out_or_a_changed_picture_discards_both_target_and_selection() {
    for change in 0..8 {
        let o = aid();
        let item = o.ground_items[0].item.id;
        let mut g = picker(o);
        g.act(Action::ChooseSupply(item), 3);
        let mut v = g.view.as_deref().unwrap().clone();
        match change {
            0 => {
                assert!(matches!(g.act(Action::Back, 4), Effect::None));
                assert_eq!(g.page, Page::Skills);
            }
            1 => v.shown.revision += 1,
            2 => v.shown.input.readiness_revision += 1,
            3 => v.context.epoch += 1,
            4 => v.has_control = false,
            5 => v.abilities.clear(),
            6 => v.abilities[0].supplies.clear(),
            _ => v.actors.retain(|actor| !actor.is_self),
        }
        g.receive(Box::new(v), 5);
        assert!(g.skill.is_none() && g.aim.is_none() && g.ready);
        assert_ne!(g.page, Page::Supplies);
        assert!(matches!(
            g.act(Action::UseSelectedSupplies, 6),
            Effect::None
        ));
        assert!(matches!(g.act(Action::UsePackSupplies, 7), Effect::None));
    }
}

#[test]
fn losing_control_or_the_skill_while_aiming_forgets_the_previous_target() {
    for control in [false, true] {
        let mut g = choose_aid(aid());
        let mut v = g.view.as_deref().unwrap().clone();
        if control {
            v.abilities.clear();
        } else {
            v.has_control = false;
        }
        g.receive(Box::new(v), 2);
        assert!(g.aim.is_none() && g.cursor.is_none() && g.skill.is_none());
    }
}

#[test]
fn choosing_a_second_stack_replaces_a_single_unit_choice_or_can_be_undone() {
    let mut o = aid();
    let mut carried = o.ground_items[0].item.clone();
    let ground = carried.id;
    carried.id = ItemTarget::from_digest([4; 32]);
    let pack = carried.id;
    o.inventory.push(carried);
    let mut g = picker(o);
    g.act(Action::ChooseSupply(ground), 3);
    g.act(Action::ChooseSupply(pack), 4);
    let pending = g.skill.as_ref().unwrap();
    assert!(pending.selected(pack) && !pending.selected(ground));
    g.act(Action::ChooseSupply(pack), 5);
    assert!(matches!(
        g.act(Action::UseSelectedSupplies, 6),
        Effect::None
    ));
    let Effect::Send(input) = g.act(Action::UsePackSupplies, 7) else {
        panic!()
    };
    assert!(matches!(input.command, Cmd::Ability(id, _) if id == "bind_wounds"));
}

#[test]
fn each_cost_needs_enough_eligible_stacks_before_confirmation() {
    let mut o = aid();
    let item = o.ground_items[0].item.clone();
    let mut bandage = item.clone();
    bandage.id = ItemTarget::from_digest([4; 32]);
    let mut thread = item.clone();
    thread.id = ItemTarget::from_digest([5; 32]);
    thread.name = "fine thread".into();
    thread.known_supply = Some(SupplyView {
        id: "thread".into(),
        name: "Thread".into(),
    });
    o.inventory = vec![bandage.clone(), thread.clone()];
    let costs = &mut o
        .combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities
        .last_mut()
        .unwrap()
        .supply_costs;
    costs[0].quantity = 2;
    costs.push(AbilitySupplyCost {
        supply: "thread".into(),
        name: "Thread".into(),
        quantity: 1,
        access: SupplyAccess::CarriedOnly,
    });
    let mut g = picker(o);
    for id in [thread.id, item.id] {
        g.act(Action::ChooseSupply(id), 3);
        assert!(matches!(
            g.act(Action::UseSelectedSupplies, 4),
            Effect::None
        ));
    }
    g.act(Action::ChooseSupply(bandage.id), 5);
    let Effect::Send(input) = g.act(Action::UseSelectedSupplies, 6) else {
        panic!()
    };
    assert!(
        matches!(input.command, Cmd::AbilityWithSupplies(_, _, items)
        if items == [thread.id, item.id, bandage.id])
    );
}

#[test]
fn ordinary_skills_and_projectile_setup_bypass_the_picker() {
    for kind in [
        AbilityTargetKind::SelfOnly,
        AbilityTargetKind::DirectionalProjectile,
    ] {
        let mut o = aid();
        let a = o
            .combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .last_mut()
            .unwrap();
        a.target_kind = kind;
        a.supply_costs.clear();
        a.reach = if kind == AbilityTargetKind::SelfOnly {
            AbilityReach::SelfOnly
        } else {
            AbilityReach::Projectile
        };
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(observed_view(o)), 0);
        g.open(Page::Skills);
        let Effect::Send(input) = g.act(Action::Ability("bind_wounds".into()), 1) else {
            panic!()
        };
        match kind {
            AbilityTargetKind::SelfOnly => assert!(matches!(
                input.command,
                Cmd::Ability(_, AbilityTarget::Actor(_))
            )),
            _ => assert!(matches!(
                input.command,
                Cmd::Projectile(ProjectileStep::Start(_))
            )),
        }
        assert!(g.skill.is_none());
    }
}
