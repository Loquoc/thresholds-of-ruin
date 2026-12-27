use super::*;
use crate::tests::{cell, view};

fn stage() -> model::View {
    let mut v = view();
    v.feet = cell(0, 0).position;
    v.visible = (-2..=2).map(|x| cell(x, 0)).collect();
    v.hud.level_name = Some("Trial vault".into());
    v
}

#[test]
fn terminal_art_waits_for_the_visible_defeat_and_sliding_controls_cannot_be_hit() {
    let mut g = Game::default();
    let mut v = stage();
    g.receive(Box::new(v.clone()), 0);
    let id = v.actors.iter().find(|a| a.is_self).unwrap().id;
    v.hud.dead = true;
    v.actors.retain(|a| !a.is_self);
    v.events.push(model::Happening::Died(id));
    g.receive(Box::new(v.clone()), 100);
    let mut f = Frame::default();
    let mut c = Canvas::new(960, 580);
    let title = Picture::title();
    f.draw(&mut g, &mut c, &title, 100);
    assert_eq!(g.page, Page::Finale(None));
    assert!(g.board.sample(&v).impact);
    assert!(f.buttons.is_empty() && f.lens.is_none());
    let actual = c.pixels.clone();
    let lens = g.board.lens(&v, &c, (0, 0), tile_size(&g, &c), 100);
    g.board.draw(&v, &mut c, lens, 100, None, false);
    assert!(actual == c.pixels, "the last blow should be unobscured");

    f.draw(&mut g, &mut c, &title, 600);
    assert_eq!(g.page, Page::Finale(Some(600)));
    f.draw(&mut g, &mut c, &title, 900);
    assert_eq!(f.buttons.len(), 1);
    assert_eq!(f.buttons[0].action, Action::Open(Page::End));
    f.draw(&mut g, &mut c, &title, 1450);
    assert!(f.buttons.is_empty() && f.lens.is_none());
    f.pressed = Some((730, 490));
    f.draw(&mut g, &mut c, &title, 600 + DURATION);
    assert_eq!(g.page, Page::End);
    assert!(f.pressed.is_none());
    assert_eq!(f.buttons.len(), 3);
}

#[test]
fn live_victory_can_be_skipped_and_its_journal_survives_later_pictures() {
    let mut g = Game::default();
    let mut v = stage();
    g.receive(Box::new(v.clone()), 0);
    g.pan = (-270, 142);
    g.aim = Some(Aim::Shot);
    g.shot = Some(Shot::default());
    v.hud.victorious = true;
    v.hud.terminal = true;
    g.receive(Box::new(v.clone()), 5);
    assert!(matches!(g.page, Page::Finale(_)));
    assert!(g.shot.is_none() && g.aim.is_none());
    assert_eq!(g.pan, (0, 0));
    assert!(matches!(g.act(Action::Back, 6), Effect::None));
    assert_eq!(g.page, Page::End);
    let mut f = Frame::default();
    let journal = f.key(&mut g, KeyCode::KeyJ).unwrap();
    g.act(journal, 7);
    assert_eq!(g.page, Page::Journal);
    v.shown.revision += 1;
    g.receive(Box::new(v.clone()), 8);
    g.projectile(Some(Shot::default()));
    assert_eq!(g.page, Page::Journal);
    assert!(matches!(g.act(Action::Wait, 9), Effect::None));
    g.act(Action::Back, 10);
    assert_eq!(g.page, Page::End);
    v.hud.victorious = false;
    v.hud.terminal = false;
    g.receive(Box::new(v), 11);
    assert_eq!(g.page, Page::Field);
    assert!(!g.finished());
}

#[test]
fn both_endings_leave_room_for_the_board_and_keyboard_or_touch_navigation() {
    let title = Picture::title();
    for (w, h, won, external) in [(960, 580, false, false), (960, 1300, true, true)] {
        let mut v = stage();
        v.hud.victorious = won;
        v.hud.terminal = won;
        v.hud.dead = !won;
        v.history = vec!["T:68  A bell sounds in the vault.".into()];
        let mut g = Game {
            external,
            touch: h > w,
            ..Game::default()
        };
        g.receive(Box::new(v), 0);
        assert_eq!(g.page, Page::End, "do not replay a finished save");
        let mut f = Frame::default();
        let mut c = Canvas::new(w, h);
        f.draw(&mut g, &mut c, &title, 10);
        let (card, (dx, dy)) = layout(&c);
        let hero = (w / 2 + dx, h / 2 + dy);
        assert!(!card.inset(-60).has(hero));
        assert!(f.hit(&g, hero.0, hero.1, false).is_none());
        let crest = if won { 0xffc355 } else { 0xe1f4ef };
        assert!(c.pixels.iter().filter(|&&p| p == crest).count() > 100);
        assert_eq!(f.buttons.len(), 3);
        for b in &f.buttons {
            assert!(b.rect.h >= 50 && card.has(b.rect.center()));
            let size = if b.rect.h >= 58 { 26 } else { 21 };
            assert!(c.measure(&b.label, size) <= b.rect.w - 62, "{}", b.label);
            let (x, y) = b.rect.center();
            assert_eq!(f.hit(&g, x, y, false), Some(b.action.clone()));
        }
        let leave = &f.buttons[2];
        assert_eq!(
            leave.label,
            if external {
                "Leave game"
            } else {
                "Return to title"
            }
        );
        assert!(matches!(g.act(leave.action.clone(), 11), Effect::Leave(quit) if quit == external));
        let look = f.key(&mut g, KeyCode::Digit2).unwrap();
        g.act(look, 12);
        f.draw(&mut g, &mut c, &title, 13);
        assert_eq!(g.page, Page::Field);
        assert!(f.buttons.iter().any(|b| b.label == "Summary"));
        assert!(f
            .buttons
            .iter()
            .all(|b| matches!(b.action, Action::Open(_) | Action::Zoom(_) | Action::Center)));
        let (x, y) = f.lens.unwrap().1.pixel(g.view.as_ref().unwrap().feet);
        let inspect = f.hit(&g, x, y, false).unwrap();
        assert!(matches!(g.act(inspect, 14), Effect::None));
        assert!(matches!(g.page, Page::Inspect(_)));
        f.draw(&mut g, &mut c, &title, 15);
        assert!(f.buttons.iter().all(|b| matches!(
            b.action,
            Action::Back | Action::Open(Page::Inspect(_)) | Action::PageBy(_)
        )));
        g.act(Action::Back, 16);
        assert_eq!(g.page, Page::Field);
        g.act(Action::Back, 17);
        assert_eq!(g.page, Page::End);
    }
}

#[test]
fn a_living_finish_uses_a_distinct_emblem_and_only_reported_health() {
    let mut v = stage();
    v.hud.terminal = true;
    v.hp = Some((1, 12));
    v.history = vec!["T:2  Private note: find the vault.".into()];
    let mut g = Game::default();
    g.receive(Box::new(v.clone()), 0);
    g.recent.push("A sentinel strikes.".into());
    assert_eq!(g.page, Page::End);
    assert_eq!(
        note(&g, &v).as_deref(),
        Some("You finished with 1 of 12 health.")
    );
    v.hp = None;
    assert_eq!(
        note(&g, &v),
        None,
        "do not substitute history for missing health"
    );

    let title = Picture::title();
    let mut f = Frame::default();
    let mut c = Canvas::new(960, 580);
    for (w, h) in [(960, 580), (960, 1300)] {
        c.size(w, h);
        f.draw(&mut g, &mut c, &title, 10);
        assert_eq!(f.guidance, Some("complete"));
        let (card, _) = layout(&c);
        let crest = Rect::new(card.center().0 - 130, card.y + 16, 260, 100);
        let count = (crest.y..crest.y + crest.h)
            .flat_map(|y| (crest.x..crest.x + crest.w).map(move |x| (y * w + x) as usize))
            .filter(|i| c.pixels[*i] == 0x70dac2)
            .count();
        assert!(count > 160, "missing the light on the water");
        assert!(c.measure("You finished with 1 of 12 health.", 21) < card.w - 62);
        assert_eq!(f.buttons.len(), 3);
        for b in &f.buttons {
            let (x, y) = b.rect.center();
            assert!(card.has((x, y)));
            assert_eq!(f.hit(&g, x, y, false), Some(b.action.clone()));
        }
    }
}

#[test]
fn no_cause_score_or_timestamp_is_fabricated_for_a_finished_save() {
    let mut g = Game::default();
    let mut v = view();
    assert_eq!(note(&g, &v), None);
    v.history = vec!["T:100  You hear a bird.".into()];
    assert_eq!(note(&g, &v).as_deref(), Some("You hear a bird."));
    g.recent.push("A door opens.".into());
    assert_eq!(note(&g, &v).as_deref(), Some("A door opens."));
}

#[test]
fn a_finished_run_keeps_the_disclosed_last_attack_over_a_generic_failure_message() {
    let mut g = Game::default();
    let mut v = stage();
    let own = v.actors.iter().find(|a| a.is_self).unwrap().id;
    let foe = v.actors.iter().find(|a| !a.is_self).unwrap().id;
    g.receive(Box::new(v.clone()), 0);
    v.events.push(model::Happening::Ability {
        caster: Some(foe),
        target: Some(own),
        id: "test.unshown".into(),
        name: "Spear thrust".into(),
        strike: None,
        outcome: tor_protocol::AbilityOutcome::Applied,
    });
    v.events.push(model::Happening::Died(own));
    v.actors.clear();
    v.hud.dead = true;
    v.narration = vec!["You cannot complete your attack.".into()];
    g.receive(Box::new(v.clone()), 20);
    let text = note(&g, &v).unwrap();
    assert!(
        text.to_lowercase().contains("sentinel") && text.contains("Spear thrust"),
        "{text}"
    );
    assert!(!text.contains("test.unshown"));
    v.events.clear();
    g.receive(Box::new(v.clone()), 50);
    assert_eq!(note(&g, &v), Some(text));
}

#[test]
fn private_notes_anonymous_missed_or_unrelated_attacks_cannot_fill_a_defeat_summary() {
    use tor_protocol::AbilityOutcome::{Applied, Miss};
    let opening = stage();
    let own = opening.actors.iter().find(|a| a.is_self).unwrap().id;
    let foe = opening.actors.iter().find(|a| !a.is_self).unwrap().id;
    for (caster, target, outcome) in [
        (None, own, Applied),
        (Some(foe), own, Miss),
        (Some(own), foe, Applied),
        (Some(foe), foe, Applied),
    ] {
        let mut g = Game::default();
        g.receive(Box::new(opening.clone()), 0);
        let mut v = opening.clone();
        v.hud.dead = true;
        v.events.push(model::Happening::Ability {
            caster,
            target: Some(target),
            id: "test.hidden".into(),
            name: "Spear thrust".into(),
            strike: None,
            outcome,
        });
        v.narration = vec!["You cannot complete your attack.".into()];
        v.history.push("A private note.".into());
        g.receive(Box::new(v.clone()), 20);
        assert!(note(&g, &v).is_none());
        g.receive(Box::new(opening.clone()), 40);
        assert!(g.last_exchange.is_none());
    }
}

#[test]
fn victory_reports_the_result_without_repeating_a_status_or_showing_a_private_note() {
    let mut g = Game::default();
    let mut v = stage();
    v.hud.victorious = true;
    v.hp = Some((7, 18));
    g.recent.push("Private note: walk north".into());
    let text = note(&g, &v).unwrap();
    assert!(text.contains('7') && text.contains("18") && !text.contains("walk north"));
}

#[test]
fn the_rising_and_falling_sparks_differ_and_stop_after_the_transition() {
    let mut c = Canvas::new(300, 300);
    c.pixels.fill(INK);
    sparks(&mut c, (150, 150), 64, 320, true);
    let gold = c.pixels.clone();
    assert!(gold.iter().any(|&p| p != INK));
    c.pixels.fill(INK);
    sparks(&mut c, (150, 150), 64, 320, false);
    assert!(c.pixels != gold && c.pixels.iter().any(|&p| p != INK));
    c.pixels.fill(INK);
    sparks(&mut c, (150, 150), 64, DURATION, false);
    assert!(c.pixels.iter().all(|&p| p == INK));
}
