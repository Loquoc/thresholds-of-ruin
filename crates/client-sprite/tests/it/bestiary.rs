//! The Bestiary is local and shares the touch, mouse and keyboard controls.
use tor_sprite::{
    canvas::{Canvas, Picture},
    game::{Action, Effect, Game, Page, SaveSummary},
    touch::Touch,
    ui::Frame,
};
use winit::keyboard::KeyCode;

fn button(f: &Frame, name: &str) -> Action {
    f.buttons
        .iter()
        .find(|b| b.label == name)
        .unwrap_or_else(|| panic!("missing {name}"))
        .action
        .clone()
}

#[test]
fn portraits_pose_changes_and_page_turns_leave_the_saved_adventure_untouched() {
    let mut g = Game {
        touch: true,
        saves: vec![SaveSummary {
            name: "The ruins".into(),
            saved_at: "Today".into(),
            seed: 7,
        }],
        ..Game::default()
    };
    let mut f = Frame::default();
    let mut c = Canvas::new(960, 580);
    let title = Picture::title();
    f.draw(&mut g, &mut c, &title, 0);
    let saves = g.saves.clone();
    let open = button(&f, "Bestiary");
    assert!(matches!(g.act(open.clone(), 1), Effect::None));
    f.draw(&mut g, &mut c, &title, 5);
    for (key, name) in [
        (KeyCode::ArrowRight, "Human"),
        (KeyCode::ArrowDown, "Scout"),
        (KeyCode::Space, "Walk"),
        (KeyCode::Space, "Attack"),
    ] {
        let action = f.key(&mut g, key).unwrap();
        assert_eq!(action, button(&f, name));
        assert!(matches!(g.act(action, 10), Effect::None));
        f.draw(&mut g, &mut c, &title, 15);
    }
    let mut touch = Touch::default();
    touch.start(42, 709, 289, 20);
    let swipe = touch.page_swipe(42, 220, 281).unwrap();
    let next = f.scroll(&g, swipe).unwrap();
    assert_eq!(next, button(&f, "Next"));
    assert_eq!(Some(next.clone()), f.key(&mut g, KeyCode::PageDown));
    assert!(matches!(g.act(next, 25), Effect::None));
    f.draw(&mut g, &mut c, &title, 30);
    assert_eq!(g.page_index, 1);
    let _ = button(&f, "Red mage");
    assert_eq!(f.scroll(&g, -1), Some(button(&f, "Previous")));
    assert!(matches!(g.act(Action::Load(0), 35), Effect::None));
    let back = f.key(&mut g, KeyCode::Escape).unwrap();
    assert!(matches!(g.act(back, 40), Effect::None));
    assert_eq!((g.page, g.page_index), (Page::Title, 0));
    assert!(g.view.is_none());
    assert_eq!(g.saves, saves);
    g.act(open, 45);
    f.draw(&mut g, &mut c, &title, 50);
    assert_eq!(f.key(&mut g, KeyCode::Space), Some(button(&f, "Walk")));
}
