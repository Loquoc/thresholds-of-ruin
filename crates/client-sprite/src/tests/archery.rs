//! Automatic fire is an intention to shoot a particular visible enemy. A
//! choice of ammunition must never become a step, throw or second shot.
use super::{cell, observed_view};
use crate::{
    controls,
    game::{Action, Effect, Game, Page, Refusal, Shot},
    ui::Frame,
};
use tor_client_3d_model::{Cmd, ProjectileStep as Step, View};
use tor_client_common::test_support;
use tor_protocol::{AbilityReach, AbilityTargetKind, ItemTarget, ProjectileRangeView};
use winit::keyboard::KeyCode;

fn stack(n: u8) -> ItemTarget {
    ItemTarget::from_digest([n; 32])
}

fn range() -> ProjectileRangeView {
    ProjectileRangeView {
        short_cells: 3,
        long_cells: 6,
    }
}

pub(crate) fn archer(x: i32) -> View {
    let mut o = test_support::portable_light_observation(false);
    let abilities = &mut o
        .combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities;
    for id in ["throw", "launch"] {
        let mut ability = test_support::ability(id);
        ability.target_kind = AbilityTargetKind::DirectionalProjectile;
        ability.reach = AbilityReach::Projectile;
        abilities.push(ability);
    }
    let mut v = observed_view(o);
    v.can_act = true;
    v.feet = cell(0, 0).position;
    v.visible = (0..=8).map(|x| cell(x, 0)).collect();
    v.items.clear();
    for actor in &mut v.actors {
        if actor.is_self {
            actor.position = v.feet;
        } else {
            actor.position = cell(x, 0).position;
            actor.hostile = true;
        }
    }
    let mut arrow = v.inventory[0].clone();
    arrow.name = "Arrow".into();
    arrow.quantity = 6;
    arrow.equipped = None;
    arrow.launch_range = None;
    arrow.can_equip = false;
    for n in 31..=33 {
        arrow.id = stack(n);
        v.inventory.push(arrow.clone());
    }
    let bow = &mut v.inventory[0];
    bow.launch_range = Some(range());
    bow.name = "Shortbow".into();
    bow.equipped = Some("in hand".into());
    v
}

fn field(x: i32) -> Game {
    let mut g = Game::default();
    g.receive(Box::new(archer(x)), 0);
    g.ready = true;
    g
}

fn sent(effect: Effect) -> Step {
    let Effect::Send(input) = effect else {
        panic!("no archery action")
    };
    let Cmd::Projectile(step) = input.command else {
        panic!("expected a bow command")
    };
    step
}

fn reply(g: &mut Game, prompt: Shot) -> Effect {
    g.projectile(Some(prompt));
    g.finish_input(50)
}

fn start(g: &mut Game) {
    let at = g
        .view
        .as_ref()
        .unwrap()
        .actors
        .iter()
        .find(|a| !a.is_self)
        .unwrap()
        .position;
    assert_eq!(
        sent(g.act(Action::Cell(at, false), 1)),
        Step::Start("launch".into())
    );
    let bow = g.view.as_ref().unwrap().inventory[0].id;
    assert_eq!(
        sent(reply(
            g,
            Shot {
                items: vec![bow],
                ..Shot::default()
            }
        )),
        Step::Choose(0)
    );
}

fn ammo(ids: &[u8]) -> Shot {
    Shot {
        items: ids.iter().map(|n| stack(*n)).collect(),
        ammunition: true,
        ..Shot::default()
    }
}

fn aimed() -> Shot {
    Shot {
        aiming: true,
        range: Some(range()),
        ..Shot::default()
    }
}

fn inspect_while_waiting(g: &mut Game, touch: bool) -> Page {
    use crate::{
        canvas::{Canvas, Picture},
        touch::{Gesture, Touch, INSPECT_MS},
    };
    assert!(!g.ready);
    assert_eq!(g.page, Page::Field);
    g.touch = touch;
    let mut frame = Frame::default();
    let mut canvas = Canvas::new(1120, 700);
    let title = Picture::title();
    frame.draw(g, &mut canvas, &title, 100);
    let at = cell(1, 0).position;
    let (x, y) = frame.lens.unwrap().1.pixel(at);
    let pressed = if touch {
        let mut fingers = Touch::default();
        let pressed = frame.touch_down(g, x, y, 110);
        fingers.start(7, x, y, 110);
        frame.pressed = fingers.pressed();
        frame.draw(g, &mut canvas, &title, 110 + INSPECT_MS);
        assert_eq!(
            fingers.end(7, x, y, 110 + INSPECT_MS),
            Gesture::Press(x, y, true)
        );
        pressed
    } else {
        frame.hit(g, x, y, false)
    };
    let read = frame.release(g, (x, y), pressed, true).unwrap();
    assert_eq!(read, Action::Cell(at, true));
    assert!(matches!(g.act(read, 120 + INSPECT_MS), Effect::None));
    assert_eq!(g.page, Page::Inspect(at));
    g.page
}

fn interrupted_prompt(g: &mut Game, prompt: Shot, page: Page) {
    // The session delivers the prompt before Ready. Neither event may
    // displace the player's page, even for a single frame.
    assert!(!g.ready);
    g.projectile(Some(prompt));
    assert_eq!(g.page, page);
    assert!(g.aim.is_none());
    assert_eq!(sent(g.finish_input(800)), Step::Cancel);
    assert_eq!(g.page, page);
    assert!(!g.ready);
    g.projectile(None);
    assert!(matches!(g.finish_input(900), Effect::None));
    assert_eq!(g.page, page);
    assert!(g.ready && g.aim.is_none() && g.shot.is_none());
}

#[test]
fn delayed_manual_launch_choices_never_replace_the_pause_menu() {
    let mut g = field(2);
    let bow = g.view.as_ref().unwrap().inventory[0].id;
    g.act(Action::Open(Page::Skills), 1);
    assert_eq!(
        sent(g.act(Action::Ability("launch".into()), 2)),
        Step::Start("launch".into())
    );
    let back = Frame::default().key(&mut g, KeyCode::Escape).unwrap();
    assert!(matches!(g.act(back, 3), Effect::None));
    assert_eq!(g.page, Page::Pause);
    interrupted_prompt(
        &mut g,
        Shot {
            items: vec![bow],
            ..Shot::default()
        },
        Page::Pause,
    );
}

#[test]
fn delayed_manual_arrow_selection_cannot_arm_over_an_inspection() {
    let mut g = field(2);
    g.loadout.quiver = Some(stack(32));
    let bow = g.view.as_ref().unwrap().inventory[0].id;
    g.act(Action::Open(Page::Skills), 1);
    assert_eq!(
        sent(g.act(Action::Ability("launch".into()), 2)),
        Step::Start("launch".into())
    );
    for prompt in [
        Shot {
            items: vec![bow],
            ..Shot::default()
        },
        ammo(&[31, 32]),
    ] {
        assert!(matches!(reply(&mut g, prompt), Effect::None));
        assert_eq!(g.page, Page::Projectiles);
        assert_eq!(
            sent(g.act(Action::Projectile(Step::Choose(0)), 51)),
            Step::Choose(0)
        );
    }
    let page = inspect_while_waiting(&mut g, false);
    interrupted_prompt(&mut g, aimed(), page);
    assert_eq!(g.loadout.quiver, Some(stack(32)));
}

#[test]
fn inspecting_during_a_bow_tap_stops_the_unsent_shot() {
    for touch in [false, true] {
        let mut g = field(2);
        start(&mut g);
        assert_eq!(sent(reply(&mut g, ammo(&[31]))), Step::Choose(0));
        let page = inspect_while_waiting(&mut g, touch);
        interrupted_prompt(&mut g, aimed(), page);
        assert!(g.loadout.quiver.is_none());
    }
}

#[test]
fn a_manual_aim_skips_empty_pages_but_waits_for_the_player_to_fire() {
    let mut g = field(2);
    let bow = g.view.as_ref().unwrap().inventory[0].id;
    // The player can also reach the bow through Skills. This path asks
    // for both choices and must never infer a target from the scan.
    assert_eq!(
        sent(reply(
            &mut g,
            Shot {
                next: true,
                ..Shot::default()
            }
        )),
        Step::Next
    );
    assert!(matches!(
        reply(
            &mut g,
            Shot {
                previous: true,
                items: vec![bow],
                ..Shot::default()
            }
        ),
        Effect::None
    ));
    assert!(!g.shot.as_ref().unwrap().previous);
    assert_eq!(
        sent(g.act(Action::Projectile(Step::Choose(0)), 1)),
        Step::Choose(0)
    );
    assert_eq!(sent(reply(&mut g, page(&[], false, true))), Step::Next);
    assert!(matches!(
        reply(&mut g, page(&[31], true, false)),
        Effect::None
    ));
    assert!(!g.quivering());
    assert_eq!(g.page, Page::Projectiles);
    assert_eq!(
        sent(g.act(Action::Projectile(Step::Choose(0)), 2)),
        Step::Choose(0)
    );
    assert!(matches!(reply(&mut g, aimed()), Effect::None));
    assert_eq!(g.aim, Some(controls::Aim::Shot));
    assert_eq!(g.loadout.quiver, Some(stack(31)));
    assert_eq!(sent(g.act(Action::Back, 3)), Step::Cancel);
}

fn page(ids: &[u8], previous: bool, next: bool) -> Shot {
    Shot {
        previous,
        next,
        ..ammo(ids)
    }
}

#[test]
fn empty_pack_sections_do_not_hide_the_only_stack_before_or_after_them() {
    let mut g = field(2);
    start(&mut g);
    assert_eq!(sent(reply(&mut g, page(&[], false, true))), Step::Next);
    assert_eq!(sent(reply(&mut g, page(&[31], true, true))), Step::Next);
    assert_eq!(sent(reply(&mut g, page(&[], true, false))), Step::Previous);
    assert_eq!(
        sent(reply(&mut g, page(&[31], true, true))),
        Step::Choose(0)
    );
    assert_eq!(sent(reply(&mut g, aimed())), Step::FireCell([2, 0, 0]));
    assert_eq!(g.loadout.quiver, Some(stack(31)));
}

#[test]
fn choosing_arrows_skips_empty_sections_from_both_directions() {
    let mut g = field(2);
    let action = Frame::default().key(&mut g, KeyCode::KeyQ).unwrap();
    assert_eq!(sent(g.act(action, 0)), Step::Start("launch".into()));
    let bow = g.view.as_ref().unwrap().inventory[0].id;
    assert_eq!(
        sent(reply(
            &mut g,
            Shot {
                items: vec![bow],
                ..Shot::default()
            }
        )),
        Step::Choose(0)
    );
    let first = page(&[31], true, true);
    let gap = page(&[], true, true);
    let last = page(&[32], true, true);
    let end = page(&[], true, false);
    for p in [
        page(&[], false, true),
        first.clone(),
        gap.clone(),
        last.clone(),
    ] {
        assert_eq!(sent(reply(&mut g, p)), Step::Next);
    }
    for p in [end, last.clone(), gap.clone()] {
        assert_eq!(sent(reply(&mut g, p)), Step::Previous);
    }
    assert!(matches!(reply(&mut g, first.clone()), Effect::None));
    assert_eq!(g.page, Page::Projectiles);
    let shown = g.shot.as_ref().unwrap();
    assert!(!shown.previous && shown.next);
    assert_eq!(shown.items, [stack(31)]);
    assert_eq!(sent(g.act(Action::Projectile(Step::Next), 81)), Step::Next);
    assert_eq!(sent(reply(&mut g, gap.clone())), Step::Next);
    assert!(matches!(reply(&mut g, last), Effect::None));
    let shown = g.shot.as_ref().unwrap();
    assert!(shown.previous && !shown.next);
    assert_eq!(shown.items, [stack(32)]);
    assert_eq!(
        sent(g.act(Action::Projectile(Step::Previous), 82)),
        Step::Previous
    );
    assert_eq!(sent(reply(&mut g, gap)), Step::Previous);
    assert!(matches!(reply(&mut g, first), Effect::None));
    assert_eq!(
        sent(g.act(Action::Projectile(Step::Choose(0)), 83)),
        Step::Choose(0)
    );
    assert_eq!(sent(reply(&mut g, aimed())), Step::Cancel);
    assert_eq!(g.loadout.quiver, Some(stack(31)));
}

#[test]
fn preferred_arrows_win_after_a_gap_and_no_shot_is_sent_if_none_are_offered() {
    let mut g = field(2);
    g.loadout.quiver = Some(stack(32));
    start(&mut g);
    assert_eq!(sent(reply(&mut g, page(&[31], false, true))), Step::Next);
    assert_eq!(sent(reply(&mut g, page(&[], true, true))), Step::Next);
    assert_eq!(
        sent(reply(&mut g, page(&[33, 32], true, false))),
        Step::Choose(1)
    );
    assert_eq!(sent(reply(&mut g, aimed())), Step::FireCell([2, 0, 0]));

    let mut g = field(2);
    start(&mut g);
    assert_eq!(sent(reply(&mut g, page(&[], false, true))), Step::Next);
    assert_eq!(sent(reply(&mut g, page(&[], true, false))), Step::Cancel);
    assert!(g.notice.as_ref().unwrap().0.contains("ammunition"));
    assert!(g.loadout.quiver.is_none());
}

#[test]
fn a_bow_tap_uses_launch_even_beside_the_mob_and_when_throw_comes_first() {
    for x in [1, 2, 6] {
        let mut g = field(x);
        let at = cell(x, 0).position;
        let v = g.view.as_ref().unwrap();
        assert!(
            matches!(controls::tap(v,at),Some(Cmd::Projectile(Step::Start(id))) if id=="launch")
        );
        start(&mut g);
        assert_eq!(sent(reply(&mut g, ammo(&[31]))), Step::Choose(0));
        assert_eq!(sent(reply(&mut g, aimed())), Step::FireCell([x, 0, 0]));
        g.projectile(None);
        assert!(matches!(g.finish_input(60), Effect::None));
        assert!(matches!(g.finish_input(70), Effect::None));
        assert!(g.ready && g.aim.is_none());
    }
}

#[test]
fn an_out_of_range_enemy_never_lures_the_archer_forward() {
    let mut g = field(7);
    assert!(matches!(
        g.act(Action::Cell(cell(7, 0).position, false), 1),
        Effect::None
    ));
    assert!(g.notice.as_ref().is_some_and(|n| n.0.contains("range")));
    assert!(g.ready);
}

#[test]
fn choosing_a_quiver_is_free_and_the_preference_can_be_on_a_later_page() {
    let mut g = field(2);
    let action = Frame::default().key(&mut g, KeyCode::KeyQ).expect("quiver");
    assert_eq!(sent(g.act(action, 0)), Step::Start("launch".into()));
    let bow = g.view.as_ref().unwrap().inventory[0].id;
    assert_eq!(
        sent(reply(
            &mut g,
            Shot {
                items: vec![bow],
                ..Shot::default()
            }
        )),
        Step::Choose(0)
    );
    assert!(matches!(reply(&mut g, ammo(&[31, 32])), Effect::None));
    assert_eq!(g.page, Page::Projectiles);
    assert_eq!(
        sent(g.act(Action::Projectile(Step::Choose(1)), 3)),
        Step::Choose(1)
    );
    assert_eq!(sent(reply(&mut g, aimed())), Step::Cancel);
    g.projectile(None);
    assert!(matches!(g.finish_input(4), Effect::None));
    assert_eq!(g.page, Page::Field);
    start(&mut g);
    let mut first = ammo(&[31, 33]);
    first.next = true;
    assert_eq!(sent(reply(&mut g, first)), Step::Next);
    let mut last = ammo(&[32]);
    last.previous = true;
    assert_eq!(sent(reply(&mut g, last)), Step::Choose(0));
    assert_eq!(sent(reply(&mut g, aimed())), Step::FireCell([2, 0, 0]));
}

#[test]
fn inspecting_ground_by_hover_or_touch_is_free_and_never_opens_the_journal() {
    use crate::{
        canvas::{Canvas, Picture},
        touch::{Gesture, Touch},
    };
    let mut g = field(2);
    let mut f = Frame::default();
    let title = Picture::title();
    let mut c = Canvas::new(1120, 700);
    f.draw(&mut g, &mut c, &title, 1);
    let pos = cell(1, 0).position;
    let (x, y) = f.lens.unwrap().1.pixel(pos);
    f.mouse = Some((x, y));
    f.draw(&mut g, &mut c, &title, 300);
    assert_eq!(f.highlighted, Some(pos));
    assert_eq!(f.guidance, Some("target"));
    assert!(f.buttons.iter().all(|b| b.label != "Read journal"));
    let pane = f
        .blocked
        .iter()
        .find(|r| r.h >= 60 && r.w >= 200)
        .copied()
        .expect("free preview");
    let (u, v) = pane.center();
    assert_eq!(f.hit(&g, u, v, false), None);
    let read = f.hit(&g, x, y, true).unwrap();
    assert!(matches!(g.act(read, 320), Effect::None));
    assert_eq!(g.page, Page::Inspect(pos));
    assert!(matches!(g.act(Action::Back, 330), Effect::None));
    let mut fingers = Touch::default();
    f.mouse = None;
    g.touch = true;
    f.draw(&mut g, &mut c, &title, 360);
    let at = cell(2, 0).position;
    let (x, y) = f.lens.unwrap().1.pixel(at);
    let original = f.touch_down(&g, x, y, 400);
    fingers.start(7, x, y, 400);
    f.pressed = fingers.pressed();
    f.draw(&mut g, &mut c, &title, 401);
    f.draw(&mut g, &mut c, &title, 861);
    assert_eq!(f.highlighted, Some(at));
    assert_eq!(f.guidance, Some("target"));
    let Gesture::Press(x, y, inspect) = fingers.end(7, x, y, 880) else {
        panic!()
    };
    let read = f.release(&g, (x, y), original, inspect).unwrap();
    assert_eq!(read, Action::Cell(at, true));
    assert!(matches!(g.act(read, 881), Effect::None));
    assert_eq!(g.page, Page::Inspect(at));
    assert!(g.ready);
}

#[test]
fn disappearing_or_changed_shot_never_defaults_to_a_move_or_another_enemy() {
    for i in 0..6 {
        let mut g = field(2);
        start(&mut g);
        assert_eq!(sent(reply(&mut g, ammo(&[31]))), Step::Choose(0));
        let mut v = g.view.as_deref().unwrap().clone();
        match i {
            0 => v.actors.retain(|a| a.is_self),
            1 => {
                v.actors.iter_mut().find(|a| !a.is_self).unwrap().id =
                    tor_protocol::ActorTarget::from_digest([197; 32])
            }
            2 => v.actors.iter_mut().find(|a| !a.is_self).unwrap().hostile = false,
            3 => v.inventory[0].equipped = None,
            4 => v.inventory.retain(|item| item.id != stack(31)),
            _ => v.picture_current = false,
        }
        g.receive(Box::new(v), 90);
        assert_eq!(sent(reply(&mut g, aimed())), Step::Cancel);
        assert!(g.loadout.quiver.is_none());
    }
}

#[test]
fn idle_mouse_cannot_inspect_a_new_square_after_the_view_moves() {
    use crate::canvas::{Canvas, Picture};
    let mut g = field(2);
    let mut f = Frame::default();
    let mut c = Canvas::new(1120, 700);
    let title = Picture::title();
    f.draw(&mut g, &mut c, &title, 1);
    let at = cell(1, 0).position;
    let mouse = f.lens.unwrap().1.pixel(at);
    f.mouse = Some(mouse);
    f.draw(&mut g, &mut c, &title, 200);
    assert!(f.glance.is_some());

    g.ready = false;
    f.draw(&mut g, &mut c, &title, 300);
    g.ready = true;
    f.draw(&mut g, &mut c, &title, 400);
    assert!(f.glance.is_none());
    assert!(f.highlighted.is_none());
    assert_eq!(
        f.hit(&g, mouse.0, mouse.1, true),
        Some(Action::Cell(at, true))
    );

    f.mouse = Some((mouse.0 + 1, mouse.1));
    f.draw(&mut g, &mut c, &title, 420);
    assert!(f.glance.is_some());
    assert_eq!(f.highlighted, Some(at));
}

#[test]
fn an_unsolicited_save_warning_does_not_abandon_the_current_bow_choice() {
    let mut g = field(2);
    g.loadout.quiver = Some(stack(32));
    start(&mut g);
    g.storage_warning(
        "Saving is behind schedule; recent play may be lost if the server stops.",
        25,
    );
    assert!(!g.ready);
    assert_eq!(g.banner(30), Some("Still saving. Keep the game open."));
    assert_eq!(sent(reply(&mut g, ammo(&[31, 32]))), Step::Choose(1));
    assert_eq!(g.banner(5000), None);
    g.storage_warning("Unrecognized storage problem", 5001);
    assert_eq!(
        g.banner(5002),
        Some("Save problem. Recent turns may be at risk.")
    );
    assert!(matches!(g.act(Action::Dismiss, 5003), Effect::None));
    assert!(g.banner(5004).is_none() && !g.ready);
}

#[test]
fn a_save_refusal_stops_the_shot_without_spending_or_forgetting_the_quiver() {
    let mut g = field(2);
    g.loadout.quiver = Some(stack(32));
    start(&mut g);
    assert_eq!(sent(reply(&mut g, ammo(&[31, 32]))), Step::Choose(1));
    g.projectile(None);
    g.storage_warning("Saving is behind schedule", 50);
    g.action_refused(Refusal::Saving, 51);
    assert!(g.saving.is_none());
    assert!(matches!(g.finish_input(52), Effect::None));
    assert_eq!(
        g.banner(53),
        Some("Still saving. That action didn't start.")
    );
    assert_eq!(g.loadout.quiver, Some(stack(32)));
    assert!(g.ready && g.aim.is_none());
    assert!(matches!(g.finish_input(54), Effect::None));

    // A warning cannot hide a rejection. The words alone never prove it.
    g.storage_warning(
        "Saving is behind schedule; recent play may be lost if the server stops.",
        55,
    );
    assert_eq!(
        g.banner(56),
        Some("Still saving. That action didn't start.")
    );
    let plain = "Saving is behind schedule; request was not admitted";
    assert_ne!(
        controls::explanation(plain),
        "Still saving. That action didn't start."
    );
}

#[test]
fn refusing_a_choice_never_quivers_the_rejected_stack_or_replays_the_shot() {
    let mut g = field(2);
    start(&mut g);
    assert_eq!(sent(reply(&mut g, ammo(&[31]))), Step::Choose(0));
    g.projectile(None);
    g.loadout.refused();
    assert!(matches!(g.finish_input(3), Effect::None));
    assert_eq!(g.loadout.quiver, None);
    start(&mut g);
    assert_eq!(sent(reply(&mut g, ammo(&[]))), Step::Cancel);
    assert!(g.notice.as_ref().unwrap().0.contains("ammunition"));
}

#[test]
fn changing_character_clears_preferences_and_newly_requested_shots_use_fresh_offers() {
    let mut g = field(2);
    g.loadout.quiver = Some(stack(33));
    g.loadout.secondary = Some(stack(32));
    start(&mut g);
    let mut first = ammo(&[31]);
    first.next = true;
    assert_eq!(sent(reply(&mut g, first.clone())), Step::Next);
    let mut last = ammo(&[32]);
    last.previous = true;
    assert_eq!(sent(reply(&mut g, last)), Step::Previous);
    assert!(matches!(reply(&mut g, first), Effect::None));
    assert_eq!(g.page, Page::Projectiles);
    assert_eq!(sent(g.act(Action::Back, 64)), Step::Cancel);
    assert_eq!(g.loadout.quiver, Some(stack(33)));
    let mut next = g.view.as_deref().unwrap().clone();
    next.context.epoch += 1;
    g.receive(Box::new(next), 66);
    assert_eq!((g.loadout.secondary, g.loadout.quiver), (None, None));
}

#[test]
fn a_second_target_at_another_height_needs_a_deliberate_choice() {
    let mut g = field(2);
    let v = g.view.as_mut().unwrap();
    let mut high = v.actors.iter().find(|a| !a.is_self).unwrap().clone();
    high.id = tor_protocol::ActorTarget::from_digest([74; 32]);
    high.position.z += 1;
    let mut floor = cell(2, 0);
    floor.position = high.position;
    floor.key = "air".into();
    v.visible.push(floor);
    v.actors.push(high.clone());
    start(&mut g);
    assert_eq!(sent(reply(&mut g, ammo(&[31]))), Step::Choose(0));
    assert!(matches!(reply(&mut g, aimed()), Effect::None));
    assert!(matches!(g.page, Page::AimHeight(_)));
    assert_eq!(
        sent(g.act(Action::AimAt(high.position, high.id), 5)),
        Step::FireCell([2, 0, 1])
    );
}

#[test]
fn weapon_chips_are_visible_in_both_layouts_and_disappear_when_aiming() {
    use crate::canvas::{Canvas, Picture};
    let title = Picture::title();
    for touch in [false, true] {
        let mut g = field(2);
        g.loadout.secondary = Some(stack(32));
        g.loadout.quiver = Some(stack(31));
        g.touch = touch;
        let mut f = Frame::default();
        let mut c = Canvas::new(960, 580);
        f.draw(&mut g, &mut c, &title, 0);
        for a in [Action::Quiver, Action::SwapWeapons] {
            let b = f.buttons.iter().find(|b| b.action == a).unwrap();
            let (x, y) = b.rect.center();
            assert!(b.rect.h >= 48);
            assert_eq!(f.hit(&g, x, y, false), Some(a));
        }
        g.aim = Some(controls::Aim::Shot);
        f.draw(&mut g, &mut c, &title, 1);
        assert!(f
            .buttons
            .iter()
            .all(|b| !matches!(b.action, Action::Quiver | Action::SwapWeapons)));
    }
}

#[test]
fn inspecting_mid_aim_keeps_the_delivery_and_cannot_commit_a_second_action() {
    use crate::canvas::{Canvas, Picture};
    let mut g = field(2);
    g.projectile(Some(aimed()));
    let target = cell(2, 0).position;
    assert!(matches!(g.act(Action::Cell(target, true), 3), Effect::None));
    assert_eq!(g.page, Page::Inspect(target));
    let mut f = Frame::default();
    f.draw(&mut g, &mut Canvas::new(960, 580), &Picture::title(), 4);
    assert!(f.buttons.iter().any(|b| b.label == "Back to aiming"));
    assert!(!f.buttons.iter().any(|b| b.label == "Shoot"));
    for stray in [
        Action::Interact(target),
        Action::Step(tor_protocol::Direction::East),
        Action::Wait,
    ] {
        assert!(matches!(g.act(stray, 5), Effect::None));
        assert_eq!(g.page, Page::Inspect(target));
    }
    assert!(matches!(g.act(Action::Back, 6), Effect::None));
    assert_eq!(g.aim, Some(controls::Aim::Shot));
    assert_eq!(g.page, Page::Field);
    assert_eq!(
        sent(g.act(Action::Cell(target, false), 7)),
        Step::FireCell([2, 0, 0])
    );
}
