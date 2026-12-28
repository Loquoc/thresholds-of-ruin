use tor_sprite::{
    canvas::{Canvas, Picture},
    game::{Action, Game, SaveSummary},
    ui::Frame,
};

#[test]
fn continue_displays_the_adventure_and_seed_it_will_open() {
    let title = Picture::title();
    let summary = |name: &str, seed| SaveSummary {
        name: name.to_owned(),
        saved_at: "Today".into(),
        seed,
    };
    let draw = |first, second| {
        let mut g = Game {
            saves: vec![first, second],
            touch: true,
            ..Game::default()
        };
        let mut c = Canvas::new(960, 580);
        let mut f = Frame::default();
        f.draw(&mut g, &mut c, &title, 0);
        let r = f
            .buttons
            .iter()
            .find(|b| b.label == "Continue")
            .unwrap()
            .rect;
        let (x, y) = r.center();
        assert_eq!(f.hit(&g, x, y, false), Some(Action::Load(0)));
        let mut pixels = Vec::new();
        for y in r.y..r.y + r.h {
            let start = (y * c.w + r.x) as usize;
            pixels.extend_from_slice(&c.pixels[start..start + r.w as usize]);
        }
        pixels
    };
    let a = summary("Rogue", 7);
    let b = summary("Rogue", 100);
    let c = summary("Rogue Tutorial", 7);
    let sample = draw(a.clone(), b.clone());
    assert!(sample == draw(a.clone(), c.clone()));
    assert!(sample != draw(b.clone(), a.clone()), "missing seed");
    assert!(sample != draw(c, b), "missing adventure name");
}
