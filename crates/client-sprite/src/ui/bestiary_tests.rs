//! Exercise the real title entries, portrait cards and hit targets.
use super::*;
use crate::cast::gallery;

fn choose(f: &Frame, g: &Game, name: &str) -> Action {
    let b = f
        .buttons
        .iter()
        .find(|b| b.label == name)
        .unwrap_or_else(|| panic!("missing {name}"));
    let (x, y) = b.rect.center();
    f.hit(g, x, y, false).unwrap()
}

fn check_buttons(f: &Frame, c: &Canvas) {
    for (i, b) in f.buttons.iter().enumerate() {
        let r = b.rect;
        assert!(
            r.x >= 0 && r.y >= 0 && r.x + r.w <= c.w && r.y + r.h <= c.h,
            "{}",
            b.label
        );
        assert!(r.w >= 48 && r.h >= 48, "{}", b.label);
        for other in &f.buttons[..i] {
            let s = other.rect;
            assert!(
                r.x >= s.x + s.w || s.x >= r.x + r.w || r.y >= s.y + s.h || s.y >= r.y + r.h,
                "{} and {} overlap",
                b.label,
                other.label
            );
        }
    }
}

#[test]
fn a_title_with_saves_keeps_continue_first_and_hides_the_cast_until_requested() {
    let art = Picture::title();
    let roster = gallery();
    let mut c = Canvas::new(960, 580);
    for (w, h, touch, saved) in [
        (960, 580, true, true),
        (960, 580, false, false),
        (1280, 752, false, true),
        (960, 1400, true, false),
    ] {
        c.size(w, h);
        let mut g = Game {
            touch,
            ..Game::default()
        };
        if saved {
            g.saves.push(SaveSummary {
                name: "Understone".into(),
                saved_at: "Today".into(),
                seed: 7,
            });
        }
        let mut f = Frame::default();
        f.draw(&mut g, &mut c, &art, 0);
        assert_eq!(
            f.buttons[0].label,
            if saved { "Continue" } else { "New adventure" }
        );
        assert!(!f
            .buttons
            .iter()
            .any(|b| roster.iter().any(|(name, _)| *name == b.label)));
        check_buttons(&f, &c);
        let open = choose(&f, &g, "Bestiary");
        assert!(matches!(g.act(open, 10), Effect::None));
        f.draw(&mut g, &mut c, &art, 100);
        check_buttons(&f, &c);
        assert_eq!((f.page_count, g.page_index), (8, 0));
        for name in ["Delver", "Walk", "Attack", "Idle", "Next", "Back"] {
            let _ = choose(&f, &g, name);
        }
    }
}

#[test]
fn every_portrait_has_a_readable_label_and_a_live_button_on_the_smallest_surface() {
    let mut g = Game {
        touch: true,
        ..Game::default()
    };
    let mut f = Frame::default();
    let art = Picture::title();
    let mut c = Canvas::new(960, 580);
    f.draw(&mut g, &mut c, &art, 0);
    let open = choose(&f, &g, "Bestiary");
    g.act(open.clone(), 1);
    let roster = gallery();
    for (index, group) in roster.as_chunks::<8>().0.iter().enumerate() {
        f.draw(&mut g, &mut c, &art, 50);
        assert_eq!(g.page_index, index);
        check_buttons(&f, &c);
        for (name, _) in group {
            let b = f.buttons.iter().find(|b| b.label == *name).unwrap();
            assert!(c.measure(name, 18) <= b.rect.w - 80, "{name}");
            let button = choose(&f, &g, name);
            assert!(matches!(g.act(button, 60), Effect::None));
        }
        if index < 7 {
            let next = choose(&f, &g, "Next");
            assert!(matches!(g.act(next, 70), Effect::None));
        } else {
            assert!(f.scroll(&g, 1).is_none());
        }
    }
    let close = choose(&f, &g, "Back");
    g.act(close, 80);
    assert_eq!(g.page, Page::Title);
    g.receive(Box::new(crate::tests::view()), 90);
    assert!(matches!(g.act(open, 100), Effect::None));
    assert_eq!(
        g.page,
        Page::Field,
        "a stale button cannot cover a live game"
    );
}
