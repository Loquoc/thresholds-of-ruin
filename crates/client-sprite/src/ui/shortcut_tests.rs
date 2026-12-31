//! Drive the real menu and field hit targets. No test-only assignment path.
use super::*;
use crate::tests::observed_view;
use tor_client_common::test_support;
use tor_protocol::{AbilityTargetKind, ActorId, ItemTarget};

fn start() -> Game {
    let o = test_support::portable_light_observation(false);
    let mut v = observed_view(o.clone());
    let mut a = test_support::ability("private.blink");
    a.name = "Blink".into();
    a.target_kind = AbilityTargetKind::SelfStep;
    a.reach = tor_protocol::AbilityReach::SelfOnly;
    v.abilities = vec![model::Ability::project(&o, a)];
    assert!(v.picture_current && v.can_act && v.has_control);
    let mut g = Game {
        ready: true,
        touch: true,
        ..Game::default()
    };
    g.receive(Box::new(v), 0);
    g
}

fn paint(g: &mut Game, c: &mut Canvas) -> Frame {
    let mut f = Frame::default();
    if g.page == Page::Field {
        f.field(g, c, 100);
    } else {
        f.sheet(g, c);
    }
    assert!(!f.buttons.iter().any(|b| b.label.contains("private.")));
    f
}

fn select(g: &mut Game, c: &mut Canvas, labels: &[&str]) {
    for label in labels {
        let f = paint(g, c);
        let b = f
            .buttons
            .iter()
            .find(|b| b.label == *label)
            .unwrap_or_else(|| panic!("Missing {label} on {:?}", g.page));
        let (x, y) = b.rect.center();
        let a = f.hit(g, x, y, false).unwrap();
        assert!(matches!(g.act(a, 100), Effect::None), "{label}");
    }
}

fn bind(g: &mut Game, c: &mut Canvas) {
    select(
        g,
        c,
        &[
            "Menu",
            "Shortcuts",
            "Shortcut 1",
            "Choose a skill",
            "Blink",
            "Shortcut 2",
            "Choose an item",
            "Torch",
            "Done",
        ],
    );
    assert_eq!(g.page, Page::Field);
}

fn disabled(g: &mut Game, c: &mut Canvas, key: KeyCode, button: &Button) {
    let mut f = paint(g, c);
    let (x, y) = button.rect.center();
    assert_eq!(f.key(g, key), None);
    assert!(!f.on_board((x, y)), "disabled control exposed a map tile");
    assert_eq!(f.hit(g, x, y, false), None);
    assert!(matches!(g.act(button.action.clone(), 200), Effect::None));
    assert_eq!(g.page, Page::Field);
    assert_eq!(g.aim, None);
}

#[test]
fn a_shortcut_cannot_replace_a_target_or_fire_from_a_repeat_tap() {
    let mut c = Canvas::new(960, 580);
    let mut g = start();
    bind(&mut g, &mut c);
    let mut f = paint(&mut g, &mut c);
    let b = f
        .buttons
        .iter()
        .find(|b| b.label == "1 · Blink")
        .unwrap()
        .clone();
    let (x, y) = b.rect.center();
    assert_eq!(
        f.key(&mut g, KeyCode::Numpad1),
        Some(Action::Step(Direction::SouthWest))
    );
    assert_eq!(f.key(&mut g, KeyCode::Digit1), Some(b.action.clone()));
    assert!(matches!(g.act(b.action.clone(), 100), Effect::None));
    assert_eq!(
        g.aim,
        Some(Aim::Ability(
            "private.blink".into(),
            AbilityTargetKind::SelfStep
        ))
    );
    assert_eq!(g.cursor, None);
    let mut f = paint(&mut g, &mut c);
    assert_eq!(f.key(&mut g, KeyCode::Digit2), None);
    assert!(!f.on_board((x, y)));
    assert_eq!(f.hit(&g, x, y, false), None);
    assert!(matches!(g.act(b.action, 110), Effect::None));
    assert!(matches!(g.aim, Some(Aim::Ability(..))));
    assert!(matches!(g.act(Action::Back, 120), Effect::None));
    select(
        &mut g,
        &mut c,
        &["Menu", "Shortcuts", "Shortcut 1", "Clear shortcut", "Done"],
    );
    let mut f = paint(&mut g, &mut c);
    assert_eq!(f.key(&mut g, KeyCode::Digit1), None);
    let a = f.key(&mut g, KeyCode::Digit2).unwrap();
    let id = g.view.as_ref().unwrap().inventory[0].id;
    assert!(matches!(g.act(a, 130), Effect::None));
    assert_eq!(g.page, Page::Item(id));
}

#[test]
fn cooldown_missing_grants_and_equal_looking_items_never_redirect_a_shortcut() {
    let mut c = Canvas::new(960, 680);
    let mut g = start();
    bind(&mut g, &mut c);
    let f = paint(&mut g, &mut c);
    let find = |key: &str| f.buttons.iter().find(|b| b.label == key).unwrap();
    let skill = find("1 · Blink");
    let item = find("2 · Torch");
    let mut v = g.view.clone().unwrap();
    v.abilities[0].cooldown_remaining = 6;
    v.inventory[0].id = ItemTarget::from_digest([33; 32]);
    g.receive(v.clone(), 150);
    disabled(&mut g, &mut c, KeyCode::Digit1, skill);
    disabled(&mut g, &mut c, KeyCode::Digit2, item);
    v.abilities[0].cooldown_remaining = 0;
    v.can_act = false;
    g.receive(v.clone(), 200);
    disabled(&mut g, &mut c, KeyCode::Digit1, skill);
    v.can_act = true;
    v.picture_current = false;
    g.receive(v.clone(), 250);
    disabled(&mut g, &mut c, KeyCode::Digit1, skill);
    v.picture_current = true;
    v.abilities[0].id = "private.other".into();
    g.receive(v.clone(), 300);
    disabled(&mut g, &mut c, KeyCode::Digit1, skill);
    v.abilities[0].id = "private.blink".into();
    v.abilities[0].name = "Blink further".into();
    g.receive(v, 350);
    let restored = paint(&mut g, &mut c);
    assert!(restored
        .buttons
        .iter()
        .any(|b| b.label == "1 · Blink further" && b.rect == skill.rect));
    g.ready = false;
    disabled(&mut g, &mut c, KeyCode::Digit1, skill);
}

#[test]
fn shortcuts_belong_only_to_one_controller_character_branch_and_stream() {
    let mut c = Canvas::new(960, 580);
    for change in 0..4 {
        let mut g = start();
        bind(&mut g, &mut c);
        let mut v = g.view.clone().unwrap();
        match change {
            0 => v.has_control = false,
            1 => v.shown.actor = ActorId(77),
            2 => v.branch.0.push_str("-other"),
            _ => v.context.epoch += 1,
        }
        g.receive(v.clone(), 200);
        if !v.has_control {
            g.open(Page::Pause);
            assert!(!paint(&mut g, &mut c)
                .buttons
                .iter()
                .any(|b| b.label == "Shortcuts"));
            g.open(Page::Field);
            v.has_control = true;
            g.receive(v, 250);
        }
        let mut f = paint(&mut g, &mut c);
        assert_eq!(f.key(&mut g, KeyCode::Digit1), None);
        assert_eq!(f.key(&mut g, KeyCode::Digit2), None);
    }
}

#[test]
fn a_late_choice_does_not_bind_another_slot_or_a_new_picture() {
    let mut c = Canvas::new(960, 580);
    let mut g = start();
    select(
        &mut g,
        &mut c,
        &["Menu", "Shortcuts", "Shortcut 1", "Choose a skill"],
    );
    let f = paint(&mut g, &mut c);
    let late = f
        .buttons
        .iter()
        .find(|b| b.label == "Blink")
        .unwrap()
        .action
        .clone();
    select(
        &mut g,
        &mut c,
        &["Back", "Back", "Shortcut 2", "Choose a skill"],
    );
    let picker = g.page;
    assert!(matches!(g.act(late.clone(), 100), Effect::None));
    assert_eq!(g.page, picker);
    let mut changed = g.view.clone().unwrap();
    changed.shown.revision += 1;
    g.receive(changed, 200);
    assert_eq!(g.page, Page::Pause);
    assert!(matches!(g.act(late, 210), Effect::None));
    select(&mut g, &mut c, &["Keep playing"]);
    let mut f = paint(&mut g, &mut c);
    assert_eq!(f.key(&mut g, KeyCode::Digit1), None);
    assert_eq!(f.key(&mut g, KeyCode::Digit2), None);
}
