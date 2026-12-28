use tor_client_3d_model::{Cmd, View};
use tor_client_common::{test_support, ClientState, Palette};
use tor_protocol::{CellView, Direction, Position, StreamContext, StreamId};

pub(crate) mod archery;
pub(crate) mod skills;

pub fn view() -> View {
    observed_view(test_support::observation())
}

pub(crate) fn observed_view(observed: tor_protocol::Observation) -> View {
    let admission = !observed
        .combat
        .as_ref()
        .is_some_and(|c| c.dead || c.terminal);
    let state = ClientState::from_snapshot(serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":admission,"resume":[],"cancel":[]},
        "context":StreamContext{stream:StreamId("fixture".into()),epoch:0},
        "actor":observed.actor,"branch":"play","cursor":{"sequence":"0","tick":observed.tick.to_string()},
        "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
        "state":{"snapshot":"sprites","wizard_game":false,"revision":"0","observation":observed}
    })).unwrap()).unwrap();
    tor_client_3d_model::view(&state, &Palette::default())
}

pub fn cell(x: i32, y: i32) -> CellView {
    CellView {
        key: format!("floor{x},{y}"),
        position: Position { x, y, z: 0 },
        wall: false,
        material: String::new(),
        asset: None,
        lit: true,
        door: None,
        trap: None,
        object_presentation: None,
        stairs_up: false,
        stairs_down: false,
        place_hint: false,
        style: None,
        visible_faces: 0,
        face_overrides: vec![],
    }
}

#[test]
fn step_to_adjacent_ground_but_travel_to_known_distant_ground_only() {
    let mut v = view();
    v.feet = cell(0, 0).position;
    v.actors.retain(|a| a.is_self);
    v.visible = vec![cell(0, 0), cell(1, 0), cell(4, 1)];
    assert!(matches!(
        crate::controls::tap(&v, cell(1, 0).position),
        Some(Cmd::Move(Direction::East))
    ));
    assert!(
        matches!(crate::controls::tap(&v,cell(4,1).position),Some(Cmd::Travel(key)) if key=="floor4,1")
    );
    assert!(crate::controls::tap(&v, cell(3, 0).position).is_none());
    v.has_control = false;
    assert!(crate::controls::tap(&v, cell(1, 0).position).is_none());
}
