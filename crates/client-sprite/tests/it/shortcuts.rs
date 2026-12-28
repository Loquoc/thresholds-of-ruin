//! The same two shortcuts take the normal skill and item paths in both layouts.
use tor_client_3d_model::{self as model, Cmd, ProjectileStep};
use tor_client_common::{test_support, ClientState, Palette};
use tor_protocol::{AbilityReach, AbilityTargetKind, Snapshot};
use tor_sprite::{
    canvas::{Canvas, Picture, Rect},
    game::{Action, Effect, Game, Page},
    ui::Frame,
};
use winit::keyboard::KeyCode;

fn start(touch: bool) -> Game {
    let o = test_support::portable_light_observation(false);
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
        "context":{"stream":"shortcuts","epoch":"0"}, "actor":o.actor,
        "branch":"test","cursor":{"sequence":"0","tick":"0"},
        "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
        "state":{"snapshot":"start","wizard_game":false,"revision":"0","observation":o}
    }))
    .unwrap();
    let mut v = model::view(
        &ClientState::from_snapshot(snapshot).unwrap(),
        &Palette::default(),
    );
    let mut a = test_support::ability("fixture.launch");
    a.name = "Launch".into();
    a.target_kind = AbilityTargetKind::DirectionalProjectile;
    a.reach = AbilityReach::Projectile;
    v.abilities = vec![model::Ability::project(&o, a)];
    let mut g = Game {
        ready: true,
        touch,
        ..Game::default()
    };
    g.receive(Box::new(v), 0);
    g
}

fn bounds(f: &Frame, label: &str) -> Rect {
    f.buttons
        .iter()
        .find(|b| b.label == label)
        .unwrap_or_else(|| panic!("missing {label}"))
        .rect
}

#[test]
fn assigning_shortcuts_preserves_the_toolbar_and_does_not_spend_an_action() {
    let art = Picture::title();
    for (touch, w, h) in [
        (true, 960, 580),
        (true, 960, 680),
        (false, 960, 580),
        (false, 1330, 752),
    ] {
        let mut g = start(touch);
        let mut c = Canvas::new(w, h);
        let mut f = Frame::default();
        f.draw(&mut g, &mut c, &art, 10);
        let fixed = ["Pack", "Skills", "Look", "Map", "Wait", "Actions"];
        let positions = fixed.map(|label| bounds(&f, label));
        assert_eq!(f.key(&mut g, KeyCode::Digit1), None);
        for label in [
            "Menu",
            "Shortcuts",
            "Shortcut 1",
            "Choose a skill",
            "Launch",
            "Shortcut 2",
            "Choose an item",
            "Torch",
            "Done",
        ] {
            let (x, y) = bounds(&f, label).center();
            let action = f.hit(&g, x, y, false).unwrap();
            assert!(matches!(g.act(action, 20), Effect::None));
            f.draw(&mut g, &mut c, &art, 30);
        }
        assert!(g.ready && g.page == Page::Field && g.aim.is_none());
        assert_eq!(fixed.map(|label| bounds(&f, label)), positions);
        for (label, key) in [
            ("1 · Launch", KeyCode::Digit1),
            ("2 · Torch", KeyCode::Digit2),
        ] {
            let rect = bounds(&f, label);
            assert!(rect.x >= 0 && rect.w >= 52 && rect.x + rect.w < positions[0].x);
            assert!(f.buttons.iter().all(|b| {
                let r = b.rect;
                b.label == label
                    || r.x + r.w <= rect.x
                    || r.x >= rect.x + rect.w
                    || r.y + r.h <= rect.y
                    || r.y >= rect.y + rect.h
            }));
            let (x, y) = rect.center();
            let click = f.hit(&g, x, y, false);
            assert!(click.is_some());
            assert_eq!(click, f.key(&mut g, key));
        }
        let id = g.view.as_ref().unwrap().inventory[0].id;
        let a = f.key(&mut g, KeyCode::Digit2).unwrap();
        assert!(matches!(g.act(a, 40), Effect::None));
        assert_eq!(g.page, Page::Item(id));
        assert!(matches!(g.act(Action::Open(Page::Field), 50), Effect::None));
        f.draw(&mut g, &mut c, &art, 60);
        let (x, y) = bounds(&f, "1 · Launch").center();
        let shot = f.hit(&g, x, y, false).unwrap();
        let Effect::Send(request) = g.act(shot.clone(), 70) else {
            panic!("missing projectile chooser")
        };
        assert_eq!(request.shown, g.view.as_ref().unwrap().shown);
        assert!(
            matches!(request.command,Cmd::Projectile(ProjectileStep::Start(id)) if id == "fixture.launch")
        );
        assert!(!g.ready);
        assert!(matches!(g.act(shot, 71), Effect::None));
    }
}
