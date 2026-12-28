//! Use the presented controls and lens. Cursor movement must never move the hero.
use super::*;
use crate::tests::{cell, observed_view, skills::aid_with_relation, view};
use tor_client_3d_model::{AbilityTarget, Cmd};

fn button(f: &Frame, g: &Game, action: Action) -> Action {
    let (x, y) = f
        .buttons
        .iter()
        .find(|b| b.action == action)
        .unwrap()
        .rect
        .center();
    f.hit(g, x, y, false).unwrap()
}

fn assert_target(f: &Frame, g: &Game, at: Position) {
    assert_eq!(g.cursor, Some(at));
    assert_eq!(f.highlighted, Some(at));
    let (_, lens) = f.lens.unwrap();
    let (x, y) = lens.pixel(at);
    let half = lens.size / 2;
    for dx in [-half, 0, half - 1] {
        for dy in [-half, 0, half - 1] {
            assert!(
                f.on_board((x + dx, y + dy)),
                "tile {at:?} under a control or clipped at {lens:?}"
            );
        }
    }
    assert_eq!(f.hit(g, x, y, false), Some(Action::Cell(at, false)));
}

#[test]
fn keyboard_focus_is_visible_over_hover_and_a_touch_still_lights_the_pressed_choice() {
    let a = Rect::new(0, 0, 80, 50);
    let b = Rect::new(0, 55, 80, 50);
    let mut f = Frame {
        focus: Some(1),
        mouse: Some(a.center()),
        ..Frame::default()
    };
    assert!(!f.add(a, "Back", Action::Back));
    assert!(f.add(b, "Help", Action::Open(Page::Help)));
    f.buttons.clear();
    f.pressed = Some(a.center());
    assert!(f.add(a, "Back", Action::Back));
    assert!(!f.add(b, "Help", Action::Open(Page::Help)));
}

#[test]
fn look_follows_the_whole_tile_at_each_edge_on_pad_and_keyboard() {
    let mut c = Canvas::new(960, 580);
    let art = Picture::title();
    for touch in [false, true] {
        for zoom in [-2, 0, 3] {
            let mut g = Game {
                ready: true,
                touch,
                zoom,
                ..Game::default()
            };
            let mut v = view();
            v.visible = (-9..=9)
                .flat_map(|x| (-9..=9).map(move |y| cell(x, y)))
                .collect();
            g.receive(Box::new(v), 0);
            g.pan = (27, -15);
            g.act(Action::Look, 1);
            let mut f = Frame::default();
            f.draw(&mut g, &mut c, &art, 250);
            let before = f.lens.unwrap();
            for (key, dir, x, y) in [
                (KeyCode::ArrowDown, Direction::South, 0, 9),
                (KeyCode::ArrowRight, Direction::East, 9, 9),
                (KeyCode::ArrowUp, Direction::North, 9, -9),
                (KeyCode::ArrowLeft, Direction::West, -9, -9),
            ] {
                let at = cell(x, y).position;
                for _ in 0..18 {
                    if g.cursor == Some(at) {
                        break;
                    }
                    let step = if touch {
                        button(&f, &g, Action::Step(dir))
                    } else {
                        f.key(&mut g, key).unwrap()
                    };
                    assert!(matches!(g.act(step, 260), Effect::None));
                }
                g.tell("Take a closer look.", 265);
                f.draw(&mut g, &mut c, &art, 270);
                assert_target(&f, &g, at);
                assert_eq!(f.key(&mut g, KeyCode::Enter), Some(Action::Cell(at, true)));
                if touch {
                    assert_eq!(
                        button(&f, &g, Action::Cell(at, false)),
                        Action::Cell(at, false)
                    );
                }
            }
            assert!(g.ready);
            g.act(Action::Back, 280);
            f.draw(&mut g, &mut c, &art, 300);
            assert!(g.aim.is_none() && g.cursor.is_none());
            assert_eq!(
                f.lens.unwrap(),
                before,
                "cancel must restore the player's camera"
            );
        }
    }
}

fn preview_with_cursor() -> (Game, Frame, Canvas, Picture) {
    let mut g = Game {
        ready: true,
        touch: true,
        ..Game::default()
    };
    let mut v = view();
    v.feet = cell(0, 0).position;
    v.visible = (0..=3).map(|x| cell(x, 0)).collect();
    g.receive(Box::new(v), 0);
    g.act(Action::Look, 1);
    let mut f = Frame::default();
    let mut c = Canvas::new(1120, 700);
    let art = Picture::title();
    f.draw(&mut g, &mut c, &art, 200);
    let step = f.key(&mut g, KeyCode::ArrowRight).unwrap();
    g.act(step, 201);
    f.draw(&mut g, &mut c, &art, 202);
    assert_target(&f, &g, cell(1, 0).position);
    (g, f, c, art)
}

#[test]
fn holding_a_different_tile_previews_the_tile_that_release_will_inspect() {
    let (mut g, mut f, mut c, art) = preview_with_cursor();
    let at = cell(2, 0).position;
    let (x, y) = f.lens.unwrap().1.pixel(at);
    let original = f.touch_down(&g, x, y, 300);
    f.pressed = Some((x, y));
    f.draw(&mut g, &mut c, &art, 450);
    assert_eq!(f.highlighted, Some(at));
    assert_eq!(g.cursor, Some(cell(1, 0).position));
    assert_eq!(f.key(&mut g, KeyCode::Enter), None);
    f.draw(&mut g, &mut c, &art, 800);
    let (_, card) = f.glance.expect("tile preview");
    let bar = (card.y + card.h - 5) * c.w + card.x + 12;
    assert_eq!(c.pixels[bar as usize], SEA);
    let action = f.release(&g, (x, y), original, true).unwrap();
    assert_eq!(action, Action::Cell(at, true));
    assert!(matches!(g.act(action, 810), Effect::None));
    assert_eq!(g.page, Page::Inspect(at));
}

#[test]
fn holding_choose_does_not_promise_an_inspection_or_fire_a_shot() {
    let (mut g, mut f, mut c, art) = preview_with_cursor();
    g.aim = Some(Aim::Shot);
    f.draw(&mut g, &mut c, &art, 250);
    let (x, y) = f
        .buttons
        .iter()
        .find(|b| b.label == "Choose")
        .unwrap()
        .rect
        .center();
    let original = f.touch_down(&g, x, y, 300);
    assert!(matches!(original, Some(Action::Cell(..))));
    f.pressed = Some((x, y));
    f.draw(&mut g, &mut c, &art, 800);
    let (_, card) = f.glance.expect("cursor preview");
    let bar = (card.y + card.h - 5) * c.w + card.x + 12;
    assert_ne!(c.pixels[bar as usize], SEA);
    assert_eq!(f.release(&g, (x, y), original.clone(), true), None);
    assert_eq!(f.key(&mut g, KeyCode::Space), None);
    f.pressed = None;
    f.draw(&mut g, &mut c, &art, 830);
    assert_target(&f, &g, cell(1, 0).position);
    assert_eq!(f.key(&mut g, KeyCode::Enter), original);
}

#[test]
fn hovering_another_tile_preserves_the_arrow_target_but_a_click_uses_its_own_tile() {
    let mut c = Canvas::new(960, 580);
    let art = Picture::title();
    let here = cell(0, 0).position;
    let east = cell(1, 0).position;
    for map in [false, true] {
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        let mut v = view();
        v.feet = here;
        v.visible = vec![cell(0, 0), cell(1, 0)];
        g.receive(Box::new(v), 0);
        if map {
            g.open(Page::Map);
        } else {
            g.act(Action::Look, 1);
        }
        let mut f = Frame::default();
        f.draw(&mut g, &mut c, &art, 200);
        let step = f.key(&mut g, KeyCode::ArrowRight).unwrap();
        g.act(step, 201);
        f.draw(&mut g, &mut c, &art, 202);
        let (x, y) = f.lens.unwrap().1.pixel(here);
        f.mouse = Some((x, y));
        f.draw(&mut g, &mut c, &art, 203);
        if !map {
            assert_target(&f, &g, east);
        }
        let choice = Some(Action::Cell(east, true));
        assert_eq!(f.key(&mut g, KeyCode::Enter), choice);
        assert_eq!(f.hit(&g, x, y, false), Some(Action::Cell(here, map)));
    }
}

#[test]
fn covered_or_stale_selections_do_not_pass_through_the_confirmation_button() {
    let mut g = Game {
        ready: true,
        touch: true,
        ..Game::default()
    };
    g.receive(Box::new(view()), 0);
    g.act(Action::Look, 1);
    g.act(Action::Step(Direction::East), 2);
    let mut f = Frame::default();
    f.draw(&mut g, &mut Canvas::new(960, 580), &Picture::title(), 250);
    let (cx, cy) = f
        .buttons
        .iter()
        .find(|b| b.label == "Choose")
        .unwrap()
        .rect
        .center();
    let (x, y) = f.lens.unwrap().1.pixel(g.cursor.unwrap());
    f.blocked.push(Rect::new(x - 3, y - 3, 6, 6));
    assert_eq!(f.key(&mut g, KeyCode::Enter), None);
    assert_eq!(f.hit(&g, cx, cy, false), None);
    f.blocked.pop();
    g.cursor = None;
    assert_eq!(f.hit(&g, cx, cy, false), None);
}

#[test]
fn a_hidden_or_clipped_actor_never_receives_a_skill_from_enter_or_choose() {
    let mut c = Canvas::new(960, 580);
    let art = Picture::title();
    for touch in [false, true] {
        let mut o = aid_with_relation(false, true);
        o.visible_cells = (0..=5).map(|y| cell(0, y)).collect();
        let at = cell(0, 5).position;
        o.visible_actors[0].position = at;
        let foe = o.visible_actors[0].id;
        o.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(tor_client_common::test_support::ability("spark"));
        let mut g = Game {
            ready: true,
            touch,
            ..Game::default()
        };
        g.receive(Box::new(observed_view(o)), 0);
        g.open(Page::Skills);
        g.act(Action::Ability("spark".into()), 1);
        let mut f = Frame::default();
        f.draw(&mut g, &mut c, &art, 250);
        for _ in 0..5 {
            let step = if touch {
                button(&f, &g, Action::Step(Direction::South))
            } else {
                f.key(&mut g, KeyCode::ArrowDown).unwrap()
            };
            assert!(matches!(g.act(step, 260), Effect::None));
            f.draw(&mut g, &mut c, &art, 270);
        }
        assert_target(&f, &g, at);
        g.act(Action::Zoom(3), 275);
        f.draw(&mut g, &mut c, &art, 280);
        assert_target(&f, &g, at);
        assert!(g.ready);
        let (x, y) = f.lens.unwrap().1.pixel(at);
        f.blocked.push(Rect::new(x - 30, y - 25, 60, 50));
        for key in [KeyCode::Enter, KeyCode::Space, KeyCode::NumpadEnter] {
            assert_eq!(f.key(&mut g, key), None);
        }
        let choose = f
            .buttons
            .iter()
            .find(|b| b.label == "Choose")
            .map(|b| b.rect.center());
        assert_eq!(choose.is_some(), touch);
        if let Some((x, y)) = choose {
            assert_eq!(f.hit(&g, x, y, false), None);
        }
        f.blocked.pop();
        let confirm = if let Some((x, y)) = choose {
            f.hit(&g, x, y, false).unwrap()
        } else {
            f.key(&mut g, KeyCode::Enter).unwrap()
        };
        let Effect::Send(input) = g.act(confirm, 290) else {
            panic!()
        };
        assert!(
            matches!(input.command, Cmd::Ability(id, AbilityTarget::Actor(target)) if id == "spark" && target == foe)
        );
        assert!(!g.ready && g.cursor.is_none() && g.aim.is_none());
        f.draw(&mut g, &mut c, &art, 300);
        assert_eq!(
            f.lens.unwrap().1.pixel(g.view.as_ref().unwrap().feet),
            (480, 290)
        );
    }
}
