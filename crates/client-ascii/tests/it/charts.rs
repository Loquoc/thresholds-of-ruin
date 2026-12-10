use std::sync::Arc;
use tor_client_ascii::{App, Effect, Input, Key};
use tor_client_common::{charts::ChartPages, ClientState};
use tor_protocol::{chart_pages::*, *};

fn app() -> App {
    let mut observation = tor_client_common::test_support::observation();
    observation.charts = vec![ChartSummary {
        supported: true,
        kind: ChartKind::Monsters,
        mode: ChartMode::Live,
        status: ChartStatus::Available,
        acquired_at: Some(0),
        chart: Some("sample".into()),
        latest_attempt: None,
    }];
    observation.visible_cells.push(
        serde_json::from_value(serde_json::json!({"key":"known-stairs",
        "position":{"x":0,"y":0,"z":0},"wall":false,"lit":true,"place_hint":false,
        "stairs_up":false,"stairs_down":true,"door":null,"trap":null,"object_presentation":null}))
        .unwrap(),
    );
    let snapshot = Snapshot {
        context: StreamContext {
            stream: StreamId("chart-test".into()),
            epoch: 0,
        },
        readiness: Readiness {
            revision: 0,
            admission: true,
            resume: vec![],
            cancel: vec![],
        },
        intentions: vec![],
        travel: None,
        actor: observation.actor,
        branch: BranchId("main".into()),
        cursor: StreamCursor {
            sequence: 0,
            tick: 0,
        },
        state: Arc::new(StateView {
            snapshot: tor_protocol::SnapshotId("fixture-snapshot".into()),
            wizard_game: false,
            revision: 0,
            observation,
        }),
        has_control: true,
        history: HistoryPage {
            entries: vec![],
            older_before: None,
        },
    };
    let mut app = App::new();
    app.role = AccessRole::Player;
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();
    app
}
fn key(app: &mut App, key: Key) -> Effect {
    app.input(Input::Key { key })
}

#[test]
fn chart_modal_draws_complete_disclosure_but_never_offers_map_actions_and_escape_restores_controls()
{
    // Establish the ordinary controlling action before introducing the modal.
    // A separate same-boundary app avoids a locally pending, unsent action.
    let mut ordinary = app();
    assert_eq!(ordinary.role, AccessRole::Player);
    assert!(ordinary.state.as_ref().unwrap().has_control());
    assert!(ordinary.state.as_ref().unwrap().can_admit_intention());
    let Effect::Request(ordinary_stair_request) = key(&mut ordinary, Key::Descend) else {
        panic!("ordinary stair control must work before opening a chart")
    };
    assert!(matches!(
        *ordinary_stair_request,
        Request::Command {
            command: Command::Act {
                action: Action::Move {
                    direction: Direction::Down
                },
                ..
            },
            ..
        }
    ));
    let mut app = app();
    assert_eq!(
        app.state.as_ref().unwrap().reset_snapshot().unwrap(),
        ordinary.state.as_ref().unwrap().reset_snapshot().unwrap()
    );
    let before = app.state.as_ref().unwrap().session().clone();
    let map = tor_client_ascii::render::map_tiles(app.state.as_ref().unwrap(), &app.palette);
    assert_eq!(key(&mut app, Key::Charts), Effect::None);
    assert!(app.charts_open);
    let Effect::ChartQuery { query, .. } = key(&mut app, Key::Enter) else {
        panic!("chart query")
    };
    let state = app.state.as_ref().unwrap();
    let mut worker = ChartPages::default();
    worker.set_local_attempt(app.charts.local_attempt().unwrap());
    worker.bind(&query, "chart-test", state).unwrap();
    let page = ChartPage {
        player: None,
        context: query.context.clone(),
        branch: query.branch.clone(),
        base: query.base.clone(),
        chart: query.chart.clone(),
        kind: ChartKind::Monsters,
        mode: ChartMode::Live,
        acquired_at: 0,
        total_components: 1,
        total_records: 2,
        start: 0,
        next: None,
        records: vec![
            ChartRecord::Component(ChartComponent {
                component: 0,
                alignment: ChartAlignment::Aligned,
            }),
            ChartRecord::Row(ChartRow {
                component: 0,
                position: Some([5, -2, 9]),
                mark: ChartMark::Monster {
                    name: "painted stairs".into(),
                    asset: None,
                },
            }),
        ],
    };
    let context = state.reply_context();
    let message = ServerMessage::ChartPage {
        context: context.clone(),
        request_id: "chart-test".into(),
        page: Box::new(page.clone()),
    };
    worker
        .accept(
            &context,
            "chart-test",
            &page,
            serde_json::to_vec(&message).unwrap().len(),
            state,
        )
        .unwrap();
    app.charts
        .install(worker.presentation().unwrap(), state)
        .unwrap();
    assert!(app
        .chart_lines()
        .join("\n")
        .contains("Panel 1 at (5, -2, 9): painted stairs"));
    let mut open = tor_client_ascii::render::Canvas::default();
    open.draw(&app);
    for pressed in [
        Key::Descend,
        Key::Ascend,
        Key::Attack,
        Key::Pickup,
        Key::Wait,
        Key::Right,
    ] {
        assert_eq!(key(&mut app, pressed), Effect::None);
    }
    assert_eq!(app.input(Input::Click { x: 600, y: 400 }), Effect::None);
    assert_eq!(app.state.as_ref().unwrap().session().clone(), before);
    assert_eq!(
        tor_client_ascii::render::map_tiles(app.state.as_ref().unwrap(), &app.palette),
        map
    );
    assert_eq!(key(&mut app, Key::Escape), Effect::CancelCharts);
    assert!(!app.charts_open);
    let mut closed = tor_client_ascii::render::Canvas::default();
    closed.draw(&app);
    assert!(
        open.pixels != closed.pixels,
        "chart modal must change rendered pixels"
    );
    let Effect::Request(request) = key(&mut app, Key::Descend) else {
        panic!("ordinary stair control restored")
    };
    assert_eq!(
        request, ordinary_stair_request,
        "the chart cannot create or alter stair authority"
    );
    assert!(matches!(
        *request,
        Request::Command {
            command: Command::Act {
                action: Action::Move {
                    direction: Direction::Down
                },
                ..
            },
            ..
        }
    ));
}

#[test]
fn spectators_can_select_charts_and_a_new_observation_withholds_old_live_rows() {
    let mut app = app();
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    snapshot.has_control = false;
    snapshot.readiness.admission = false;
    app.role = AccessRole::Spectator;
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    assert!(!app.state.as_ref().unwrap().has_control());
    assert!(!app.state.as_ref().unwrap().can_admit_intention());
    assert_eq!(key(&mut app, Key::Descend), Effect::None);
    assert_eq!(key(&mut app, Key::Charts), Effect::None);
    assert!(matches!(
        key(&mut app, Key::Enter),
        Effect::ChartQuery { .. }
    ));
    let mut next = app.state.as_ref().unwrap().state().clone();
    next.revision += 1;
    next.snapshot = tor_protocol::SnapshotId(format!("fixture-display-{}", next.revision));
    next.observation.charts[0].status = ChartStatus::Inactive;
    next.observation.charts[0].chart = None;
    next.observation.charts[0].acquired_at = None;
    app.update(StreamUpdate {
        context: app.state.as_ref().unwrap().context().clone(),
        actor: next.observation.actor,
        branch: app.state.as_ref().unwrap().branch().clone(),
        cursor: StreamCursor {
            sequence: 1,
            tick: next.observation.tick,
        },
        body: UpdateBody::Observation {
            state: Arc::new(next),
            event: None,
        },
    })
    .unwrap();
    assert!(app.charts.display().is_none());
    assert!(app.chart_lines().join("\n").contains("inactive"));
    assert_eq!(key(&mut app, Key::Escape), Effect::CancelCharts);
}

#[test]
fn successful_snapshot_recovery_cancels_chart_selection_but_invalid_replacement_is_atomic() {
    let mut app = app();
    assert_eq!(key(&mut app, Key::Charts), Effect::None);
    assert!(matches!(
        key(&mut app, Key::Enter),
        Effect::ChartQuery { .. }
    ));
    assert_eq!(app.charts.selected(), Some(ChartKind::Monsters));
    assert!(app.charts.loading());
    let original = app.state.as_ref().unwrap().reset_snapshot().unwrap();

    // An old epoch is invalid; neither the world nor the pending selection changes.
    assert!(app.replace_snapshot(original.clone()).is_err());
    assert_eq!(
        app.state.as_ref().unwrap().reset_snapshot().unwrap(),
        original
    );
    assert_eq!(app.charts.selected(), Some(ChartKind::Monsters));
    assert!(app.charts.loading());

    let mut replacement = original;
    replacement.context.epoch += 1;
    app.replace_snapshot(replacement.clone()).unwrap();
    assert!(app.charts_open);
    assert_eq!(app.charts.selected(), None);
    assert!(!app.charts.loading());
    assert!(app.charts.display().is_none());
    let Effect::ChartQuery { query, .. } = key(&mut app, Key::Enter) else {
        panic!("recovery must allow a new pure chart query from the catalog")
    };
    assert_eq!(query.context, replacement.context);
    assert_eq!(query.cursor, None);
}

#[test]
fn replacing_transport_owner_returns_to_chart_catalog_instead_of_reusing_pending_selection() {
    let mut app = app();
    assert_eq!(key(&mut app, Key::Charts), Effect::None);
    assert!(matches!(
        key(&mut app, Key::Enter),
        Effect::ChartQuery { .. }
    ));
    assert!(app.charts.loading());
    let replacement =
        ClientState::from_snapshot(app.state.as_ref().unwrap().reset_snapshot().unwrap()).unwrap();
    app.set_state(replacement);
    assert_eq!(app.charts.selected(), None);
    assert!(!app.charts.loading());
    assert!(matches!(
        key(&mut app, Key::Enter),
        Effect::ChartQuery { .. }
    ));
}

#[test]
fn chart_timeout_returns_to_catalog_without_actions_and_old_view_timeout_is_ignored() {
    let mut app = app();
    assert_eq!(key(&mut app, Key::Charts), Effect::None);
    let Effect::ChartQuery { query, .. } = key(&mut app, Key::Enter) else {
        panic!("chart query")
    };
    let before = app.state.as_ref().unwrap().session().clone();
    let mut stale = query.clone();
    stale.context.epoch += 1;
    let attempt = app.charts.local_attempt();
    app.chart_cancelled(&stale, attempt);
    assert!(app.charts.loading());
    assert_eq!(app.charts.selected(), Some(ChartKind::Monsters));
    app.chart_cancelled(&query, attempt);
    assert!(app.charts_open);
    assert!(!app.charts.loading());
    assert_eq!(app.charts.selected(), None);
    assert!(app.status.contains("timed out"));
    assert_eq!(app.state.as_ref().unwrap().session().clone(), before);
    assert!(matches!(
        key(&mut app, Key::Enter),
        Effect::ChartQuery { .. }
    ));
}

#[test]
fn mapping_modal_renders_sparse_historical_stairs_and_wall_normal_without_map_or_operation_authority(
) {
    let mut app = app();
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let observation = &mut Arc::make_mut(&mut snapshot.state).observation;
    observation.visible_cells.clear();
    observation.charts[0].kind = ChartKind::Mapping;
    observation.charts[0].mode = ChartMode::Historical;
    observation.charts[0].supported = false;
    app.set_state(ClientState::from_snapshot(snapshot.clone()).unwrap());
    let tiles = tor_client_ascii::render::map_tiles(app.state.as_ref().unwrap(), &app.palette);
    assert_eq!(key(&mut app, Key::Charts), Effect::None);
    let Effect::ChartQuery { query, .. } = key(&mut app, Key::Enter) else {
        panic!("mapping query")
    };
    let state = app.state.as_ref().unwrap();
    let mut worker = ChartPages::default();
    worker.set_local_attempt(app.charts.local_attempt().unwrap());
    worker.bind(&query, "mapping", state).unwrap();
    let page = ChartPage {
        player: None,
        context: query.context.clone(),
        branch: query.branch.clone(),
        base: query.base.clone(),
        chart: query.chart.clone(),
        kind: ChartKind::Mapping,
        mode: ChartMode::Historical,
        acquired_at: 0,
        total_components: 1,
        total_records: 5,
        start: 0,
        next: None,
        records: vec![
            ChartRecord::Component(ChartComponent {
                component: 0,
                alignment: ChartAlignment::Aligned,
            }),
            ChartRecord::Row(ChartRow {
                component: 0,
                position: Some([0, 0, 0]),
                mark: ChartMark::Mapping {
                    fact: MappingMark::WallFace {
                        normal: Some([0, -1, 0]),
                    },
                },
            }),
            ChartRecord::Row(ChartRow {
                component: 0,
                position: Some([0, 0, 0]),
                mark: ChartMark::Mapping {
                    fact: MappingMark::Stairs,
                },
            }),
            ChartRecord::Row(ChartRow {
                component: 0,
                position: Some([0, 0, 0]),
                mark: ChartMark::Mapping {
                    fact: MappingMark::TrapPresence,
                },
            }),
            ChartRecord::Row(ChartRow {
                component: 0,
                position: Some([0, 0, 2]),
                mark: ChartMark::Mapping {
                    fact: MappingMark::Passage,
                },
            }),
        ],
    };
    let context = state.reply_context();
    let message = ServerMessage::ChartPage {
        context: context.clone(),
        request_id: "mapping".into(),
        page: Box::new(page.clone()),
    };
    worker
        .accept(
            &context,
            "mapping",
            &page,
            serde_json::to_vec(&message).unwrap().len(),
            state,
        )
        .unwrap();
    let old_presentation = worker.presentation().unwrap();
    app.install_chart_presentation(old_presentation.clone());
    let text = app.chart_lines().join("\n");
    assert!(text.contains("Saved map 1/2 | Panel 1 | Height 0"));
    assert_eq!(key(&mut app, Key::Right), Effect::None);
    assert!(app
        .chart_lines()
        .join("\n")
        .contains("Saved map 2/2 | Panel 1 | Height 2"));
    assert_eq!(key(&mut app, Key::Left), Effect::None);
    assert!(app
        .chart_lines()
        .join("\n")
        .contains("Saved map 1/2 | Panel 1 | Height 0"));
    for label in [
        "Mapping: historical",
        "Unsupported in the current scope",
        "wall face (normal 0, -1, 0)",
        "stairs presence",
        "trap presence",
    ] {
        assert!(text.contains(label), "{text}");
    }
    let initial_tick = app.state.as_ref().unwrap().state().observation.tick;
    assert_eq!(key(&mut app, Key::Ascend), Effect::None);
    assert!(app.chart_lines()[0].ends_with("Height 2"));
    assert_eq!(key(&mut app, Key::RunRight), Effect::None);
    assert!(app.chart_lines()[0].ends_with("Height 2"));
    assert_eq!(key(&mut app, Key::Descend), Effect::None);
    assert_eq!(app.chart_lines().join("\n"), text);
    assert_eq!(
        app.state.as_ref().unwrap().state().observation.tick,
        initial_tick
    );
    let mut canvas = tor_client_ascii::render::Canvas::default();
    canvas.draw(&app);
    for pressed in [Key::Attack, Key::Pickup, Key::Wait] {
        assert_eq!(key(&mut app, pressed), Effect::None);
    }
    assert_eq!(
        app.state.as_ref().unwrap().reset_snapshot().unwrap(),
        snapshot
    );
    assert_eq!(
        tor_client_ascii::render::map_tiles(app.state.as_ref().unwrap(), &app.palette),
        tiles
    );
    // Follow the same historical sample to a fresh observation. An old reply
    // must not paint rows, and a fresh reply should keep the selected height.
    assert_eq!(key(&mut app, Key::Ascend), Effect::None);
    for (sequence, token, acquired_at, height) in [
        (1, "same-sample-new-boundary", 0, 2),
        (2, "new-acquisition", 2, 0),
    ] {
        let state = app.state.as_ref().unwrap();
        let mut next = state.state().clone();
        next.revision += 1;
        next.snapshot = SnapshotId(format!("fresh-chart-{sequence}"));
        next.observation.tick = sequence;
        next.observation.charts[0].chart = Some(token.into());
        next.observation.charts[0].acquired_at = Some(acquired_at);
        app.update(StreamUpdate {
            context: state.context().clone(),
            actor: next.observation.actor,
            branch: state.branch().clone(),
            cursor: StreamCursor {
                sequence,
                tick: next.observation.tick,
            },
            body: UpdateBody::Observation {
                state: Arc::new(next),
                event: None,
            },
        })
        .unwrap();
        assert!(!app.chart_lines().join("\n").contains("Saved map"));
        app.install_chart_presentation(old_presentation.clone());
        assert!(!app.chart_lines().join("\n").contains("Saved map"));

        let state = app.state.as_ref().unwrap();
        let query = app.charts.next_query().unwrap();
        let mut worker = ChartPages::default();
        worker.set_local_attempt(app.charts.local_attempt().unwrap());
        worker.bind(&query, "fresh-map", state).unwrap();
        let mut current = page.clone();
        current.context = query.context.clone();
        current.branch = query.branch.clone();
        current.base = query.base.clone();
        current.chart = query.chart.clone();
        current.acquired_at = acquired_at;
        let context = state.reply_context();
        let bytes = serde_json::to_vec(&ServerMessage::ChartPage {
            context: context.clone(),
            request_id: "fresh-map".into(),
            page: Box::new(current.clone()),
        })
        .unwrap()
        .len();
        worker
            .accept(&context, "fresh-map", &current, bytes, state)
            .unwrap();
        app.install_chart_presentation(worker.presentation().unwrap());
        let lines = app.chart_lines();
        assert!(
            lines[0].ends_with(&format!("Height {height}")),
            "{}",
            lines[0]
        );
        assert!(
            lines.iter().all(|line| !line.contains('@')),
            "no orientation data"
        );
    }

    assert_eq!(key(&mut app, Key::Escape), Effect::CancelCharts);
    assert!(app
        .state
        .as_ref()
        .unwrap()
        .state()
        .observation
        .visible_cells
        .is_empty());
}

#[test]
fn delayed_timeout_cannot_cancel_a_reselected_chart_on_the_same_picture() {
    let mut app = app();
    assert_eq!(key(&mut app, Key::Charts), Effect::None);
    let Effect::ChartQuery {
        query: old,
        attempt: first,
    } = key(&mut app, Key::Enter)
    else {
        panic!("first read-only chart query");
    };
    let state = app.state.as_ref().unwrap();
    let before = state.reset_snapshot().unwrap();
    let mut worker = app.charts.clone();
    worker.bind(&old, "first", state).unwrap();
    assert!(worker.reject("first"));
    let old_failure = worker.presentation().unwrap();

    assert_eq!(key(&mut app, Key::Tab), Effect::CancelCharts);
    let Effect::ChartQuery {
        query: new,
        attempt: second,
    } = key(&mut app, Key::Enter)
    else {
        panic!("second read-only chart query");
    };
    assert_eq!(old, new, "same authorized picture and sample");
    assert_ne!(first, second, "distinct native attempts");
    app.chart_cancelled(&old, Some(first));
    app.install_chart_presentation(old_failure);
    assert!(
        app.charts.loading(),
        "old timeout or failure cancelled the new chart attempt"
    );
    app.chart_cancelled(&new, Some(second));
    assert!(
        !app.charts.loading(),
        "current timeout still cancels the load"
    );
    assert_eq!(
        app.state.as_ref().unwrap().reset_snapshot().unwrap(),
        before
    );
}

#[test]
fn saved_floor_keyboard_selection_installs_older_sample_and_moves_only_chart_height() {
    let mut app = app();
    let before = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    key(&mut app, Key::Charts);
    key(&mut app, Key::Down);
    let Effect::SavedMappingCatalog { query, attempt } = key(&mut app, Key::Enter) else {
        panic!("explicit saved floor catalog");
    };
    let catalog = Arc::new(SavedMappingCatalog {
        request: (*query).clone(),
        entries: ["newer-map", "earlier-map"]
            .map(|chart| SavedMappingEntry {
                chart: chart.into(),
                acquired_at: 0,
                label: Some("Lower Halls".into()),
            })
            .to_vec(),
    });
    app.install_saved_map_catalog(&query, attempt, Ok(catalog.clone()));
    assert_eq!(
        app.chart_lines()
            .iter()
            .filter(|line| line.contains("Lower Halls"))
            .count(),
        2
    );
    assert_eq!(key(&mut app, Key::Down), Effect::None);
    let Effect::ChartQuery {
        query: selected,
        attempt: selection,
    } = key(&mut app, Key::Enter)
    else {
        panic!("saved map selection");
    };
    assert_eq!(selected.chart, "earlier-map");
    let state = app.state.as_ref().unwrap();
    let mut worker = ChartPages::default();
    worker.install_saved_mappings(catalog, state).unwrap();
    worker.bind(&selected, "older-map-request", state).unwrap();
    worker.set_local_attempt(selection);
    let page = ChartPage {
        player: Some(ChartPlayerPosition {
            component: 0,
            position: [0, 0, 0],
        }),
        context: selected.context.clone(),
        branch: selected.branch.clone(),
        base: selected.base.clone(),
        chart: selected.chart.clone(),
        kind: ChartKind::Mapping,
        mode: ChartMode::Historical,
        acquired_at: 0,
        total_components: 1,
        total_records: 3,
        start: 0,
        next: None,
        records: vec![
            ChartRecord::Component(ChartComponent {
                component: 0,
                alignment: ChartAlignment::Aligned,
            }),
            ChartRecord::Row(ChartRow {
                component: 0,
                position: Some([0, 0, 0]),
                mark: ChartMark::Mapping {
                    fact: MappingMark::Doorway,
                },
            }),
            ChartRecord::Row(ChartRow {
                component: 0,
                position: Some([0, 0, 2]),
                mark: ChartMark::Mapping {
                    fact: MappingMark::Stairs,
                },
            }),
        ],
    };
    worker
        .accept(
            &state.reply_context(),
            "older-map-request",
            &page,
            1024,
            state,
        )
        .unwrap();
    let earlier_display = worker.presentation().unwrap();
    app.install_chart_presentation(earlier_display.clone());
    assert_eq!(app.charts.display().unwrap().rows.len(), 2);
    let lower = app.chart_lines();
    assert!(lower.iter().any(|line| line.starts_with('@')));
    let mut lower_pixels = tor_client_ascii::render::Canvas::default();
    lower_pixels.draw(&app);
    assert_eq!(key(&mut app, Key::Ascend), Effect::None);
    let upper = app.chart_lines();
    assert!(!upper.iter().any(|line| line.contains('@')));
    assert_ne!(lower, upper);
    let mut upper_pixels = tor_client_ascii::render::Canvas::default();
    upper_pixels.draw(&app);
    assert_ne!(
        lower_pixels.pixels, upper_pixels.pixels,
        "selected height renders different pixels"
    );
    assert_eq!(key(&mut app, Key::Descend), Effect::None);
    assert_eq!(app.chart_lines(), lower);
    assert_eq!(key(&mut app, Key::Tab), Effect::CancelCharts);
    assert_eq!(
        key(&mut app, Key::Enter),
        Effect::None,
        "reuse the same catalog"
    );
    let Effect::ChartQuery { query: next, .. } = key(&mut app, Key::Enter) else {
        panic!("different saved map");
    };
    assert_eq!(next.chart, "newer-map");
    app.install_chart_presentation(earlier_display);
    app.chart_cancelled(&selected, Some(selection));
    assert!(app.charts.loading() && app.charts.display().is_none());
    assert_eq!(
        app.state.as_ref().unwrap().reset_snapshot().unwrap(),
        before
    );
}
