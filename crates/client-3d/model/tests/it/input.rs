use tor_client_3d_model::{request_from, Cmd};
use tor_protocol::Request;

#[test]
fn choosing_filters_uses_the_presented_controller_and_never_a_gameplay_action() {
    let state = super::projection::state();
    let shown = state.reply_context();
    let policy = tor_protocol::AutoPickupPolicy {
        categories: vec![tor_protocol::ItemClass::Food],
        recover_own: true,
    };
    let choose = |revision| Cmd::AutoPickup {
        revision,
        policy: policy.clone(),
    };
    assert_eq!(
        request_from(&state, &shown, choose(4)),
        Ok(Request::SetAutoPickup {
            context: shown.input.clone(),
            branch: shown.branch.clone(),
            revision: 4,
            policy: policy.clone(),
        })
    );
    assert!(request_from(&state, &shown, choose(0)).is_err());
    let mut stale = shown.clone();
    stale.input.readiness_revision += 1;
    assert!(request_from(&state, &stale, choose(5)).is_err());
    let mut snapshot = state.reset_snapshot().unwrap();
    snapshot.has_control = false;
    snapshot.readiness.admission = false;
    let spectator = tor_client_common::ClientState::from_snapshot(snapshot).unwrap();
    assert!(request_from(&spectator, &spectator.reply_context(), choose(5)).is_err());
}

#[test]
fn a_command_keeps_the_disclosed_input_boundary_instead_of_acquiring_current_authority() {
    let state = super::projection::state();
    let current = state.reply_context();
    assert!(matches!(
        request_from(&state, &current, Cmd::Control),
        Ok(Request::AcquireControl)
    ));
    let mut cases = Vec::new();
    let mut value = current.clone();
    value.input.stream.epoch += 1;
    cases.push(("stream", value));
    let mut value = current.clone();
    value.input.readiness_revision += 1;
    cases.push(("readiness", value));
    let mut value = current.clone();
    value.branch.0 = "abandoned".into();
    cases.push(("branch", value));
    let mut value = current.clone();
    value.revision += 1;
    cases.push(("revision", value));
    let mut value = current.clone();
    value.cursor.sequence += 1;
    cases.push(("cursor", value));
    let mut value = current;
    value.actor.0 += 1;
    cases.push(("actor", value));
    let accepted: Vec<_> = cases
        .into_iter()
        .filter_map(|(name, shown)| {
            request_from(&state, &shown, Cmd::Control)
                .is_ok()
                .then_some(name)
        })
        .collect();
    assert!(
        accepted.is_empty(),
        "stale boundaries were silently restamped: {accepted:?}"
    );
}
