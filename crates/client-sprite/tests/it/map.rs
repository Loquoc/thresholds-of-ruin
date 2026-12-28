//! Navigate via the same map hit targets and keyboard input as the player.
use tor_client_3d_model::{self as model, Cmd};
use tor_client_common::{test_support, ClientState, Palette};
use tor_protocol::*;
use tor_sprite::{
    canvas::{Canvas, Picture},
    game::{Action, Effect, Game, Page},
    ui::Frame,
};
use winit::keyboard::KeyCode;

fn adventure() -> Game {
    let mut o = test_support::observation();
    o.visible_actors[0].position.z = 1;
    o.visible_actors[0].airborne = true;
    for (x, up, down) in [(0, true, false), (1, false, false), (4, false, true)] {
        let mut cell: CellView = serde_json::from_value(serde_json::json!({
            "key":format!("private-{x}"), "position":Position {x,y:0,z:0}, "lit":true,
            "stairs_up":up,"stairs_down":down
        }))
        .unwrap();
        if x == 1 {
            cell.trap = Some(
                serde_json::from_value(serde_json::json!({
                    "id":TrapTarget::from_digest([88;32]),"family":null,"reachable":true
                }))
                .unwrap(),
            );
        }
        o.visible_cells.push(cell);
    }
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
        "context":{"stream":"map","epoch":"0"}, "actor":o.actor,
        "branch":"test","cursor":{"sequence":"0","tick":"0"},
        "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
        "state":{"snapshot":"start","wizard_game":false,"revision":"0","observation":o}
    }))
    .unwrap();
    let v = model::view(
        &ClientState::from_snapshot(snapshot).unwrap(),
        &Palette::default(),
    );
    let mut g = Game {
        ready: true,
        touch: true,
        ..Game::default()
    };
    g.receive(Box::new(v), 0);
    g
}

fn choose(g: &mut Game, label: &str) -> Effect {
    let mut c = Canvas::new(960, 580);
    let picture = Picture::title();
    let mut f = Frame::default();
    g.page_index = 0;
    loop {
        f.draw(g, &mut c, &picture, 1);
        assert!(f.buttons.iter().all(|b| !b.label.contains("private-")));
        if let Some(b) = f.buttons.iter().find(|b| b.label == label) {
            let (x, y) = b.rect.center();
            let a = f.hit(g, x, y, false).unwrap();
            return g.act(a, 2);
        }
        assert!(
            g.page_index + 1 < f.page_count,
            "{label} missing from {:?}",
            g.page
        );
        g.page_index += 1;
    }
}

#[test]
fn a_flying_creature_does_not_hide_the_trap_under_it() {
    let mut g = adventure();
    let above = g
        .view
        .as_ref()
        .unwrap()
        .actors
        .iter()
        .find(|a| !a.is_self)
        .unwrap()
        .position;
    assert!(matches!(g.act(Action::Cell(above, true), 1), Effect::None));
    assert!(matches!(choose(&mut g, "Ground below"), Effect::None));
    assert_eq!(g.page, Page::Inspect(Position { z: 0, ..above }));
    let Effect::Send(input) = choose(&mut g, "Study trap") else {
        panic!()
    };
    assert!(matches!(input.command,Cmd::ExamineTrap(id) if id==TrapTarget::from_digest([88;32])));
}

#[test]
fn tapping_a_known_stair_inspects_before_travelling() {
    let mut g = adventure();
    g.open(Page::Map);
    for label in ["Known stairs", "Stairs down"] {
        assert!(matches!(choose(&mut g, label), Effect::None));
    }
    assert_eq!(g.page, Page::Inspect(Position { x: 4, y: 0, z: 0 }));
    assert!(g.ready);
    let Effect::Send(input) = choose(&mut g, "Go here") else {
        panic!()
    };
    assert!(matches!(input.command, Cmd::Travel(key) if key=="private-4"));
}

#[test]
fn a_delayed_map_walk_identifies_a_blocker_when_play_resumes() {
    let mut g = adventure();
    g.open(Page::Map);
    for label in ["Known stairs", "Stairs down"] {
        assert!(matches!(choose(&mut g, label), Effect::None));
    }
    let Effect::Send(input) = choose(&mut g, "Go here") else {
        panic!("walk towards the stairs");
    };
    assert!(matches!(input.command, Cmd::Travel(key) if key == "private-4"));
    g.journey_delayed();
    let mut viewed = g.view.clone().unwrap();
    viewed.travel = Some(TravelStatus {
        id: EntryId("private-walk".into()),
        destination: "private-4".into(),
        completed_steps: 2,
        phase: TravelPhase::Blocked,
    });
    viewed.narration = vec!["You can no longer see the yeti.".into()];
    g.receive(viewed, 10);
    assert_eq!(g.banner(11), Some("Waiting for your walk to finish."));
    assert!(matches!(g.finish_input(12), Effect::None));
    assert_eq!(g.page, Page::Field);
    assert_eq!(g.banner(13), Some("Your path is blocked."));
    assert_eq!(g.recent.last().unwrap(), "You can no longer see the yeti.");
    assert!(g.banner(4000).is_none());
}

#[test]
fn map_magnification_does_not_change_the_adventure_camera() {
    let mut g = adventure();
    g.zoom = 2;
    g.pan = (12, -3);
    g.open(Page::Map);
    let mut c = Canvas::new(960, 580);
    let mut f = Frame::default();
    let picture = Picture::title();
    f.draw(&mut g, &mut c, &picture, 1);
    let (_, initial) = f.lens.unwrap();
    let zoom = f.key(&mut g, KeyCode::Equal).expect("map zoom key");
    assert!(matches!(g.act(zoom, 2), Effect::None));
    f.draw(&mut g, &mut c, &picture, 3);
    assert!(f.lens.unwrap().1.size > initial.size);
    assert!(matches!(choose(&mut g, "Fit map"), Effect::None));
    f.draw(&mut g, &mut c, &picture, 4);
    assert_eq!(f.lens.unwrap().1, initial);
    assert_eq!((g.zoom, g.pan), (2, (12, -3)));
}

#[test]
fn an_item_on_the_landing_does_not_replace_the_climb_choice() {
    let mut g = adventure();
    let v = g.view.as_mut().unwrap();
    v.items.push(model::GroundItem {
        id: ItemTarget::from_digest([11; 32]),
        position: v.feet,
        name: "torch".into(),
        description: String::new(),
        model: model::ItemModel::Torch,
        surface: Default::default(),
        corpse_model: model::CreatureModel::Placeholder,
        corpse_seed: None,
        corpse_gender: None,
        class: ItemClass::Tool,
        quantity: 1,
        reachable: true,
    });
    let feet = v.feet;
    g.open(Page::Inspect(feet));
    let Effect::Send(input) = choose(&mut g, "Ascend") else {
        panic!()
    };
    assert!(matches!(input.command, Cmd::Move(Direction::Up)));
}
