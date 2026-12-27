//! Exercise controls from disclosed views in both input layouts.
use tor_client_3d_model as model;
use tor_client_common::{test_support, ClientState, Palette};
use tor_protocol::*;
use tor_sprite::{
    board::Lens,
    canvas::{Canvas, Picture, SEA},
    controls::Aim,
    game::{Game, Page},
    ui::Frame,
};

fn start(touch: bool, up: bool) -> Game {
    let mut o = test_support::observation();
    o.visible_cells.push(
        serde_json::from_value(serde_json::json!({
            "key":"landing","position":o.position,"lit":true,"stairs_up":up
        }))
        .unwrap(),
    );
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
        "context":{"stream":"bar","epoch":"0"}, "actor":o.actor,
        "branch":"test","cursor":{"sequence":"0","tick":"0"},
        "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
        "state":{"snapshot":"start","wizard_game":false,"revision":"0","observation":o}
    }))
    .unwrap();
    let mut v = model::view(
        &ClientState::from_snapshot(snapshot).unwrap(),
        &Palette::default(),
    );
    v.narration = vec!["You move east.".into()];
    v.hud.goal = Some("Return the seal.".into());
    let mut g = Game {
        ready: true,
        touch,
        ..Game::default()
    };
    g.receive(Box::new(v), 10);
    assert_eq!(g.page, Page::Field);
    g
}

fn center(f: &Frame, label: &str) -> (i32, i32) {
    f.buttons
        .iter()
        .rev()
        .find(|b| b.label == label)
        .unwrap_or_else(|| panic!("missing {label}"))
        .rect
        .center()
}

#[test]
fn recentering_a_field_selection_returns_to_the_hero_without_ending_look() {
    use tor_sprite::game::{Action, Effect};
    use winit::keyboard::KeyCode;
    let art = Picture::title();
    let mut c = Canvas::new(960, 580);
    for touch in [false, true] {
        let mut g = start(touch, false);
        let mut f = Frame::default();
        let feet = g.view.as_ref().unwrap().feet;
        g.pan = (620, -180);
        g.act(Action::Look, 100);
        g.act(Action::Step(Direction::East), 101);
        f.draw(&mut g, &mut c, &art, 200);
        let at = g.cursor.unwrap();
        let (x, y) = f.lens.unwrap().1.pixel(at);
        assert_eq!(f.hit(&g, x, y, false), Some(Action::Cell(at, false)));
        let recenter = if touch {
            let (x, y) = center(&f, "Recenter");
            f.hit(&g, x, y, false).unwrap()
        } else {
            f.key(&mut g, KeyCode::Home).unwrap()
        };
        assert!(matches!(g.act(recenter, 210), Effect::None));
        f.draw(&mut g, &mut c, &art, 220);
        assert_eq!(f.lens.unwrap().1.pixel(feet), (480, 290));
        assert!(g.ready && g.cursor.is_none() && g.aim == Some(Aim::Inspect));
        assert!(!f.buttons.iter().any(|b| b.label == "Choose"));
        assert_eq!(
            f.key(&mut g, KeyCode::Enter),
            Some(Action::Cell(feet, true))
        );
    }
}

#[test]
fn flanked_player_can_choose_one_body_without_redirecting_or_firing_on_a_friend() {
    use tor_sprite::game::{Action, Effect};
    let art = Picture::title();
    let mut c = Canvas::new(960, 580);
    for touch in [false, true] {
        let mut g = start(touch, false);
        let mut f = Frame::default();
        let v = g.view.as_mut().unwrap();
        let mut east = v.actors.iter().find(|a| !a.is_self).unwrap().clone();
        east.name = "snake".into();
        east.hostile = true;
        east.position = v.feet;
        east.position.x += 1;
        let mut west = east.clone();
        west.id = ActorTarget::from_digest([56; 32]);
        west.position.x -= 2;
        v.actors.retain(|a| a.is_self);
        v.actors.extend([east, west.clone()]);
        f.draw(&mut g, &mut c, &art, 20);
        let (x, y) = center(&f, "Attack…");
        let attack = f.hit(&g, x, y, false).unwrap();
        assert!(matches!(g.act(attack.clone(), 21), Effect::None));
        assert!(g.ready);
        f.draw(&mut g, &mut c, &art, 22);
        let (x, y) = center(&f, "West  ·  Attack snake");
        let choice = f.hit(&g, x, y, false).unwrap();
        g.act(Action::Back, 23);
        assert_eq!(g.page, Page::Field);
        assert!(g.ready);
        g.act(attack.clone(), 24);
        let mut newer = g.view.clone().unwrap();
        newer.shown.cursor.tick += 1;
        g.receive(newer, 25);
        assert_eq!(g.page, Page::Field);
        g.act(attack.clone(), 26);
        let last = g.view.as_mut().unwrap().actors.last_mut().unwrap();
        last.id = ActorTarget::from_digest([80; 32]);
        assert!(matches!(g.act(choice.clone(), 27), Effect::None));
        let last = g.view.as_mut().unwrap().actors.last_mut().unwrap();
        last.id = west.id;
        last.hostile = false;
        assert!(matches!(g.act(choice.clone(), 28), Effect::None));
        g.view.as_mut().unwrap().actors.retain(|a| a.id != west.id);
        assert!(matches!(g.act(choice.clone(), 29), Effect::None));
        assert!(g.ready);
        g.view.as_mut().unwrap().actors.push(west.clone());
        let Effect::Send(input) = g.act(choice, 30) else {
            panic!("target dropped")
        };
        assert!(matches!(input.command, model::Cmd::Attack(id) if id == west.id));
        assert!(!g.ready);
        f.draw(&mut g, &mut c, &art, 40);
        g.ready = true;
        g.view
            .as_mut()
            .unwrap()
            .actors
            .retain(|a| a.is_self || a.id == west.id);
        f.draw(&mut g, &mut c, &art, 41);
        let (x, y) = center(&f, "Attack");
        let single = f.hit(&g, x, y, false).unwrap();
        let Effect::Send(input) = g.act(single, 42) else {
            panic!("lost one-tap attack")
        };
        assert!(matches!(input.command, model::Cmd::Attack(id) if id == west.id));
    }
}

#[test]
fn entering_combat_does_not_turn_a_repeat_wait_tap_into_an_attack() {
    let art = Picture::title();
    for touch in [true, false] {
        for (w, h) in [(960, 580), (1330, 752)] {
            let mut g = start(touch, false);
            let mut c = Canvas::new(w, h);
            let mut f = Frame::default();
            f.draw(&mut g, &mut c, &art, 20);
            let bar = ["Pack", "Skills", "Look", "Map", "Wait", "Actions"];
            let original = bar.map(|label| center(&f, label));
            g.view
                .as_mut()
                .unwrap()
                .actors
                .iter_mut()
                .find(|a| !a.is_self)
                .unwrap()
                .hostile = true;
            f.draw(&mut g, &mut c, &art, 40);
            assert!(f.buttons.iter().any(|b| b.label == "Attack"));
            let (x, y) = original[4];
            assert_eq!(f.hit(&g, x, y, false), Some(tor_sprite::game::Action::Wait));
            assert_eq!(bar.map(|label| center(&f, label)), original);
        }
    }
}

#[test]
fn health_feedback_survives_a_refresh_but_never_holds_input_or_replays() {
    let art = Picture::title();
    for touch in [true, false] {
        let mut g = start(touch, false);
        g.view.as_mut().unwrap().hp = Some((17, 20));
        let mut after = g.view.clone().unwrap();
        after.hp = Some((9, 20));
        g.receive(after.clone(), 100);
        let mut c = Canvas::new(960, 580);
        let mut f = Frame::default();
        // Let the actual injury flash play at the same cadence as a slow
        // tablet. A single 280ms frame deliberately advances by at most 60ms.
        for time in (100..=380).step_by(40) {
            f.draw(&mut g, &mut c, &art, time);
            if time < 300 {
                assert!(g.board.presenting(time));
            }
        }
        assert!(!g.board.presenting(380));
        g.receive(after.clone(), 390);
        f.draw(&mut g, &mut c, &art, 400);
        let recent = c.pixels[53 * 960 + 198];
        let frame = |c: &Canvas| {
            (21..43)
                .map(|y| c.pixels[y * 960 + 220..y * 960 + 270].to_vec())
                .collect::<Vec<_>>()
        };
        let signed = frame(&c);
        g.receive(after.clone(), 1240);
        f.draw(&mut g, &mut c, &art, 1890);
        assert_ne!(
            recent,
            c.pixels[53 * 960 + 198],
            "unchanged picture erased the trail"
        );
        assert_ne!(
            signed,
            frame(&c),
            "no amount shown next to the health total"
        );
        let final_bar = c.pixels[53 * 960 + 198];
        g.receive(after, 1900);
        f.draw(&mut g, &mut c, &art, 1910);
        assert_eq!(c.pixels[53 * 960 + 198], final_bar);
        assert!(g.ready && !g.board.presenting(1910));
    }
}

#[test]
fn aiming_does_not_keep_a_journal_button_over_the_target() {
    let art = Picture::title();
    let mut f = Frame::default();
    let mut c = Canvas::new(960, 580);
    for touch in [true, false] {
        let mut g = start(touch, false);
        g.aim = Some(Aim::Shot);
        f.draw(&mut g, &mut c, &art, 20);
        assert!(!f.buttons.iter().any(|b| b.label == "Read journal"));
        assert!(f.buttons.iter().any(|b| b.label == "Cancel"));
    }
}

#[test]
fn a_brief_move_message_gives_way_to_the_objective_and_remains_in_history() {
    let mut g = start(true, false);
    let mut f = Frame::default();
    let mut c = Canvas::new(960, 580);
    let art = Picture::title();
    f.draw(&mut g, &mut c, &art, 20);
    let banner = |c: &Canvas| {
        c.pixels[(c.h - 164) as usize * c.w as usize..(c.h - 104) as usize * c.w as usize].to_vec()
    };
    let width = |f: &Frame| {
        f.buttons
            .iter()
            .find(|b| b.label == "Read journal")
            .unwrap()
            .rect
            .w
    };
    assert_eq!(width(&f), c.measure("You move east.", 20) + 30);
    let first = banner(&c);
    f.draw(&mut g, &mut c, &art, 8000);
    assert_eq!(width(&f), c.measure("Return the seal.", 20) + 30);
    assert!(
        first != banner(&c),
        "the old move message obscured the goal"
    );
    assert!(g.recent.iter().any(|s| s == "You move east."));
    assert!(f.buttons.iter().any(|b| b.label == "Read journal"));
}

#[test]
fn a_nearby_stair_is_an_option_and_resume_is_a_prompt() {
    let art = Picture::title();
    let mut g = start(true, true);
    let mut c = Canvas::new(960, 580);
    let mut f = Frame::default();
    let edge = |f: &Frame, c: &Canvas, label: &str| {
        let r = f.buttons.iter().find(|b| b.label == label).unwrap().rect;
        c.pixels[(r.y * c.w + r.center().0) as usize]
    };
    f.draw(&mut g, &mut c, &art, 20);
    let pos = center(&f, "Ascend");
    assert_eq!(edge(&f, &c, "Ascend"), edge(&f, &c, "Wait"));
    g.view.as_mut().unwrap().can_resume = true;
    f.draw(&mut g, &mut c, &art, 30);
    assert_eq!(pos, center(&f, "Resume"));
    assert_ne!(edge(&f, &c, "Resume"), edge(&f, &c, "Wait"));
}

#[test]
fn stair_direction_is_legible_while_the_character_covers_the_landing() {
    let mut g = start(true, true);
    let mut c = Canvas::new(128, 128);
    let q = Lens {
        x: 64,
        y: 64,
        size: 64,
    };
    g.board
        .draw(g.view.as_ref().unwrap(), &mut c, q, 100, None, false);
    let count = (32..56)
        .map(|y| {
            c.pixels[y * 128 + 32..y * 128 + 56]
                .iter()
                .filter(|&&p| p == SEA)
                .count()
        })
        .sum::<usize>();
    assert!(count >= 24, "No upward stair marker by the character");
}
