//! Paging through the title guide is read-only and uses the regular controls.
use tor_sprite::{
    canvas::{Canvas, Picture},
    game::{Action, Effect, Game, Page},
    touch::Touch,
    ui::Frame,
};
use winit::keyboard::KeyCode;

#[test]
fn a_swipe_and_a_page_key_turn_the_same_guide_without_selecting_a_row() {
    let mut g = Game {
        touch: true,
        ..Game::default()
    };
    let mut f = Frame::default();
    let title = Picture::title();
    let mut c = Canvas::new(960, 580);
    f.draw(&mut g, &mut c, &title, 0);
    let (x, y) = f
        .buttons
        .iter()
        .find(|b| b.label == "How to play")
        .unwrap()
        .rect
        .center();
    let open = f.hit(&g, x, y, false).unwrap();
    assert!(matches!(g.act(open, 1), Effect::None));
    f.draw(&mut g, &mut c, &title, 2);
    assert_eq!((g.page, g.page_index, f.page_count), (Page::Help, 0, 5));
    let mut touch = Touch::default();
    touch.start(7, 480, 420, 3);
    touch.moved(7, 490, 245);
    let step = touch.page_swipe(7, 490, 245).unwrap();
    let next = f.scroll(&g, step).unwrap();
    assert_eq!(next, Action::PageBy(1));
    assert_eq!(f.key(&mut g, KeyCode::PageDown), Some(next.clone()));
    assert!(matches!(g.act(next, 4), Effect::None));
    f.draw(&mut g, &mut c, &title, 5);
    assert_eq!(g.page_index, 1);
    let close = f.key(&mut g, KeyCode::Escape).unwrap();
    assert!(matches!(g.act(close, 6), Effect::None));
    assert_eq!((g.page, g.page_index), (Page::Title, 0));
    assert!(g.view.is_none());
}
