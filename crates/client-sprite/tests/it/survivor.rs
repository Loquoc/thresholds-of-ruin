//! A terminal observation can leave the player alive without announcing a victory.
use tor_client_3d_model as model;
use tor_client_common::{test_support, ClientState, Palette};
use tor_sprite::{
    canvas::{Canvas, Picture},
    game::{Action, Effect, Game, Page},
    ui::Frame,
};
use winit::keyboard::KeyCode;

fn observed(terminal: bool) -> model::View {
    let mut o = test_support::observation();
    let combat = o.combat.as_mut().unwrap();
    combat.hp = 1;
    combat.terminal = terminal;
    o.ready = !terminal;
    o.tick = if terminal { 1 } else { 0 };
    let revision = o.tick.to_string();
    let snapshot = serde_json::from_value(serde_json::json!({
        "readiness":{"revision":revision,"admission":!terminal,"resume":[],"cancel":[]},
        "context":{"stream":"arena","epoch":"0"},"actor":o.actor,
        "branch":"play","cursor":{"sequence":revision,"tick":revision},
        "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
        "state":{"snapshot":"arena","wizard_game":false,"revision":revision,"observation":o}
    }))
    .unwrap();
    model::view(
        &ClientState::from_snapshot(snapshot).unwrap(),
        &Palette::default(),
    )
}

#[test]
fn a_living_finish_plays_once_and_remains_read_only() {
    let mut g = Game {
        touch: true,
        ready: true,
        ..Game::default()
    };
    g.receive(Box::new(observed(false)), 0);
    assert_eq!(g.page, Page::Field);
    let v = observed(true);
    assert!(!v.hud.victorious && !v.hud.dead && v.hud.terminal);
    g.receive(Box::new(v.clone()), 10);
    assert!(matches!(g.page, Page::Finale(_)));
    let mut f = Frame::default();
    let art = Picture::title();
    let mut c = Canvas::new(960, 580);
    f.draw(&mut g, &mut c, &art, 500);
    f.draw(&mut g, &mut c, &art, 2000);
    assert_eq!(g.page, Page::End);
    assert_eq!(f.guidance, Some("complete"));
    let review = f
        .buttons
        .iter()
        .find(|b| b.label == "Look around")
        .unwrap()
        .rect
        .center();
    let look = f.hit(&g, review.0, review.1, false).unwrap();
    assert!(matches!(g.act(look, 2001), Effect::None));
    g.receive(Box::new(v), 2002);
    assert_eq!(g.page, Page::Field);
    assert!(matches!(g.act(Action::Wait, 2003), Effect::None));
    let back = f.key(&mut g, KeyCode::Escape).unwrap();
    assert!(matches!(g.act(back, 2004), Effect::None));
    assert_eq!(g.page, Page::End);
    f.draw(&mut g, &mut c, &art, 2010);
    assert_eq!(f.guidance, Some("complete"));
    assert_eq!(g.view.as_ref().unwrap().hp, Some((1, 12)));
}
