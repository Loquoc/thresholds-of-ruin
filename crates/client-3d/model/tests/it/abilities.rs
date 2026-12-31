//! Granted abilities chosen and aimed from the server's disclosed catalog.
use tor_client_3d_model::{request_from, view, AbilityTarget, Cmd};
use tor_client_common::{test_support, ClientState, Palette};
use tor_protocol::*;

/// A valid catalog entry: each target kind has the reach the server pairs it with.
fn ability(id: &str, target: AbilityTargetKind) -> AbilityView {
    let reach = match target {
        AbilityTargetKind::SelfOnly | AbilityTargetKind::SelfStep => AbilityReach::SelfOnly,
        AbilityTargetKind::DirectionalProjectile => AbilityReach::Projectile,
        AbilityTargetKind::DirectionalRay => AbilityReach::UntilObstruction,
        _ => AbilityReach::Sight { range: 6 },
    };
    AbilityView {
        target_kind: target,
        reach,
        weapon_selection: false,
        ..test_support::ability(id)
    }
}

fn state() -> ClientState {
    let mut observed = test_support::observation();
    let stats = observed
        .combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap();
    stats.abilities.extend([
        ability("magic_missile", AbilityTargetKind::Actor),
        ability("frost_ray", AbilityTargetKind::DirectionalRay),
        ability("lunge", AbilityTargetKind::SelfStep),
        ability("heal_self", AbilityTargetKind::SelfOnly),
        ability("arrow", AbilityTargetKind::DirectionalProjectile),
    ]);
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness": {"revision": "0", "admission": true, "resume": [], "cancel": []},
        "context": StreamContext { stream: StreamId("abilities".into()), epoch: 0 },
        "actor": observed.actor, "branch": "play", "cursor": {"sequence": "0", "tick": "0"},
        "has_control": true, "intentions": [], "history": {"entries": [], "older_before": null},
        "state": {"snapshot":"fixture-snapshot","wizard_game": false, "revision": "0", "observation": observed},
    }))
    .unwrap();
    ClientState::from_snapshot(snapshot).unwrap()
}

fn action(state: &ClientState, command: Cmd) -> Result<Action, String> {
    match request_from(state, &state.reply_context(), command)? {
        Request::Command {
            command: Command::Act { action, .. },
            ..
        } => Ok(action),
        other => panic!("expected an action, got {other:?}"),
    }
}

#[test]
fn return_plane_uses_an_ordinary_authorized_action() {
    assert_eq!(action(&state(), Cmd::ReturnPlane), Ok(Action::ReturnPlane));
    let mut snapshot = state().reset_snapshot().unwrap();
    snapshot.has_control = false;
    snapshot.readiness.admission = false;
    let observer = ClientState::from_snapshot(snapshot).unwrap();
    assert!(action(&observer, Cmd::ReturnPlane).is_err());
}

fn used(id: &str, aim: AbilityAim) -> Action {
    Action::UseAbility {
        id: id.into(),
        invocation: AbilityInvocation {
            aim,
            weapon: WeaponSelection::Default,
        },
        supplies: SupplySelection::Carried,
    }
}

#[test]
fn granted_abilities_are_listed_without_the_basic_attack() {
    let projected = view(&state(), &Palette::default());
    let listed: Vec<_> = projected.abilities.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(
        listed,
        ["magic_missile", "frost_ray", "lunge", "heal_self", "arrow"]
    );
    assert_eq!(
        projected.abilities[1].target,
        AbilityTargetKind::DirectionalRay
    );
}

#[test]
fn projected_actor_choices_match_the_command_check_for_each_relationship() {
    for relationship in [
        None,
        Some((false, true)),
        Some((false, false)),
        Some((true, false)),
    ] {
        let mut snapshot = state().reset_snapshot().unwrap();
        let o = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
        let own = o.self_target;
        let other = o.visible_actors[0].id;
        let combat = o.combat.as_mut().unwrap();
        if let Some((allied, hostile)) = relationship {
            combat.actors.push(CombatActorView {
                actor: other,
                allied,
                hostile,
                injury: Injury::Healthy,
            });
        }
        combat
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(AbilityView {
                target_kind: AbilityTargetKind::SelfOrAlly,
                reach: AbilityReach::SelfOrAlly {
                    range: AbilityAllyRange::Touch,
                },
                ..test_support::ability("bind_wounds")
            });
        let current = ClientState::from_snapshot(snapshot).unwrap();
        let projected = view(&current, &Palette::default());
        let aid = projected
            .abilities
            .iter()
            .find(|a| a.id == "bind_wounds")
            .unwrap();
        assert!(aid.accepts_actor(own));
        assert_eq!(
            aid.accepts_actor(other),
            relationship == Some((true, false))
        );
        for a in &projected.abilities {
            for who in [own, other, ActorTarget::from_digest([99; 32])] {
                let command = Cmd::Ability(a.id.clone(), AbilityTarget::Actor(who));
                assert_eq!(
                    a.accepts_actor(who),
                    action(&current, command).is_ok(),
                    "{} for {who:?} with {relationship:?}",
                    a.id
                );
            }
        }
    }
}

#[test]
fn abilities_are_aimed_as_their_target_kind_requires() {
    let state = state();
    let foe = ActorTarget::from_digest([2; 32]);
    let own = ActorTarget::from_digest([1; 32]);
    assert_eq!(
        action(
            &state,
            Cmd::Ability("magic_missile".into(), AbilityTarget::Actor(foe))
        ),
        Ok(used(
            "magic_missile",
            AbilityAim::ActorTarget { target: foe }
        ))
    );
    assert_eq!(
        action(
            &state,
            Cmd::Ability(
                "frost_ray".into(),
                AbilityTarget::Direction(Direction::West)
            )
        ),
        Ok(used(
            "frost_ray",
            AbilityAim::DirectionalRay {
                direction: Direction::West
            }
        ))
    );
    assert_eq!(
        action(
            &state,
            Cmd::Ability("lunge".into(), AbilityTarget::Direction(Direction::South))
        ),
        Ok(used(
            "lunge",
            AbilityAim::SelfStep {
                direction: Direction::South
            }
        ))
    );
    assert_eq!(
        action(
            &state,
            Cmd::Ability("heal_self".into(), AbilityTarget::Actor(own))
        ),
        Ok(used("heal_self", AbilityAim::ActorTarget { target: own }))
    );
    for refused in [
        Cmd::Ability(
            "magic_missile".into(),
            AbilityTarget::Direction(Direction::North),
        ),
        Cmd::Ability("frost_ray".into(), AbilityTarget::Actor(foe)),
        Cmd::Ability("heal_self".into(), AbilityTarget::Actor(foe)),
        Cmd::Ability("unknown".into(), AbilityTarget::Actor(foe)),
    ] {
        assert!(action(&state, refused).is_err());
    }
}

#[test]
fn explicit_sources_use_disclosed_touch_for_both_actor_and_directional_skills() {
    let mut snapshot = state().reset_snapshot().unwrap();
    let o = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    let own = o.self_target;
    let mut torch = test_support::portable_light_observation(false)
        .inventory
        .remove(0);
    let item = torch.id;
    torch.known_supply = Some(SupplyView {
        id: "fuel".into(),
        name: "Fuel".into(),
    });
    o.ground_items.push(GroundItemView {
        item: torch,
        presentation: None,
        position: Position { x: 0, y: 1, z: 0 },
        reachable: false,
        supply_reachable: true,
    });
    let abilities = &mut o
        .combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities;
    for a in abilities
        .iter_mut()
        .filter(|a| matches!(a.id.as_str(), "heal_self" | "frost_ray" | "lunge" | "arrow"))
    {
        a.supply_costs.push(AbilitySupplyCost {
            supply: "fuel".into(),
            name: "Fuel".into(),
            quantity: 1,
            access: SupplyAccess::CarriedOrGroundTouch,
        });
    }
    let current = ClientState::from_snapshot(snapshot).unwrap();
    let projected = view(&current, &Palette::default());
    let heal = projected
        .abilities
        .iter()
        .find(|a| a.id == "heal_self")
        .unwrap();
    assert_eq!(heal.name, "Heal Self");
    assert_eq!(heal.supplies.len(), 1);
    assert_eq!(heal.supplies[0].item, item);
    assert!(!heal.supplies[0].carried && !projected.items[0].reachable);
    let target = AbilityTarget::Actor(own);
    let east = AbilityTarget::Direction(Direction::East);
    let towards_self = AbilityAim::ActorTarget { target: own };
    for (id, aim, expected) in [
        ("heal_self", target, towards_self),
        (
            "frost_ray",
            east,
            AbilityAim::DirectionalRay {
                direction: Direction::East,
            },
        ),
        (
            "lunge",
            east,
            AbilityAim::SelfStep {
                direction: Direction::East,
            },
        ),
    ] {
        // The existing automatic route remains available to all clients.
        assert_eq!(
            action(&current, Cmd::Ability(id.into(), aim)),
            Ok(used(id, expected))
        );
        assert_eq!(
            action(
                &current,
                Cmd::AbilityWithSupplies(id.into(), aim, vec![item])
            ),
            Ok(Action::UseAbility {
                id: id.into(),
                invocation: AbilityInvocation {
                    aim: expected,
                    weapon: WeaponSelection::Default
                },
                supplies: SupplySelection::Explicit {
                    items: vec![SelectedSupply {
                        cost_ordinal: 0,
                        item
                    }]
                },
            })
        );
    }
    let exact = || Cmd::AbilityWithSupplies("heal_self".into(), target, vec![item]);
    let mut stale = current.reply_context();
    stale.input.readiness_revision += 1;
    assert!(request_from(&current, &stale, exact()).is_err());
    for invalid in [
        Cmd::AbilityWithSupplies("heal_self".into(), target, vec![]),
        Cmd::AbilityWithSupplies("heal_self".into(), target, vec![item, item]),
        Cmd::AbilityWithSupplies(
            "heal_self".into(),
            AbilityTarget::Actor(ActorTarget::from_digest([2; 32])),
            vec![item],
        ),
        Cmd::AbilityWithSupplies("arrow".into(), east, vec![item]),
    ] {
        assert!(action(&current, invalid).is_err());
    }
    let mut changed = current.reset_snapshot().unwrap();
    std::sync::Arc::make_mut(&mut changed.state)
        .observation
        .ground_items[0]
        .supply_reachable = false;
    let changed = ClientState::from_snapshot(changed).unwrap();
    assert!(action(&changed, exact()).is_err());
    assert!(view(&changed, &Palette::default())
        .abilities
        .iter()
        .all(|a| a.supplies.is_empty()));
}

#[test]
fn only_a_disclosed_hold_can_be_escaped_and_it_names_its_holder() {
    let mut observed = test_support::observation();
    let hold = HoldTarget::from_digest([21; 32]);
    observed.linked_holds = vec![LinkedHold {
        target: hold,
        holder: Some(ActorTarget::from_digest([2; 32])),
    }];
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness": {"revision": "0", "admission": true, "resume": [], "cancel": []},
        "context": StreamContext { stream: StreamId("holds".into()), epoch: 0 },
        "actor": observed.actor, "branch": "play", "cursor": {"sequence": "0", "tick": "0"},
        "has_control": true, "intentions": [], "history": {"entries": [], "older_before": null},
        "state": {"snapshot":"fixture-snapshot","wizard_game": false, "revision": "0", "observation": observed},
    }))
    .unwrap();
    let state = ClientState::from_snapshot(snapshot).unwrap();
    let projected = view(&state, &Palette::default());
    assert_eq!(projected.holds.len(), 1);
    assert_eq!(projected.holds[0].label, "sentinel");
    assert_eq!(
        action(&state, Cmd::Escape(hold)),
        Ok(Action::Escape { hold })
    );
    assert!(action(&state, Cmd::Escape(HoldTarget::from_digest([22; 32]))).is_err());
}

#[test]
fn examining_a_trap_sends_only_for_an_unknown_one_within_reach() {
    let mut observed = test_support::observation();
    let near = TrapTarget::from_digest([41; 32]);
    let known = TrapTarget::from_digest([42; 32]);
    let cell = |x: i32, id, family| CellView {
        object_presentation: None,
        lit: true,
        key: format!("cell-{x}"),
        position: Position { x, y: 0, z: 0 },
        wall: false,
        material: String::new(),
        trap: Some(TrapView {
            id,
            family,
            reachable: true,
        }),
        door: None,
        asset: None,
        stairs_up: false,
        stairs_down: false,
        place_hint: false,
        style: None,
        visible_faces: 0,
        face_overrides: Vec::new(),
    };
    observed.visible_cells = vec![cell(0, near, None), cell(1, known, Some(TrapFamily::Arrow))];
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness": {"revision": "0", "admission": true, "resume": [], "cancel": []},
        "context": StreamContext { stream: StreamId("traps".into()), epoch: 0 },
        "actor": observed.actor, "branch": "play", "cursor": {"sequence": "0", "tick": "0"},
        "has_control": true, "intentions": [], "history": {"entries": [], "older_before": null},
        "state": {"snapshot":"fixture-snapshot","wizard_game": false, "revision": "0", "observation": observed},
    }))
    .unwrap();
    let state = ClientState::from_snapshot(snapshot).unwrap();
    assert_eq!(
        action(&state, Cmd::ExamineTrap(near)),
        Ok(Action::ExamineTrap { trap: near })
    );
    assert!(
        action(&state, Cmd::ExamineTrap(known)).is_err(),
        "already known"
    );
    assert!(action(&state, Cmd::ExamineTrap(TrapTarget::from_digest([43; 32]))).is_err());
}

#[test]
fn paused_work_is_resumed_or_cancelled_only_when_the_server_offers_it() {
    let observed = test_support::observation();
    let snapshot = |offered: bool| -> ClientState {
        let ids = if offered { vec!["work"] } else { vec![] };
        let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
            "readiness": {"revision": "1", "admission": false, "resume": ids, "cancel": ids},
            "context": StreamContext { stream: StreamId("work".into()), epoch: 0 },
            "actor": observed.actor, "branch": "play", "cursor": {"sequence": "0", "tick": "0"},
            "has_control": true,
            "intentions": [{"actor": observed.actor, "branch": "play", "intention": "work",
                            "entry_id": "root", "phase": "suspended"}],
            "history": {"entries": [], "older_before": null},
            "state": {"snapshot":"fixture-snapshot","wizard_game": false, "revision": "0", "observation": observed},
        }))
        .unwrap();
        ClientState::from_snapshot(snapshot).unwrap()
    };
    let offered = snapshot(true);
    let projected = view(&offered, &Palette::default());
    assert!(projected.can_resume && projected.can_cancel);
    let request =
        |state: &ClientState, command| request_from(state, &state.reply_context(), command);
    assert!(matches!(
        request(&offered, Cmd::Resume),
        Ok(Request::Command { command: Command::ResumeIntention { intention, .. }, .. }) if intention.0 == "work"
    ));
    assert!(matches!(
        request(&offered, Cmd::Cancel),
        Ok(Request::Command { command: Command::CancelIntention { intention, step: None, .. }, .. }) if intention.0 == "work"
    ));
    let withheld = snapshot(false);
    let projected = view(&withheld, &Palette::default());
    assert!(!projected.can_resume && !projected.can_cancel);
    assert!(
        request(&withheld, Cmd::Resume).is_err(),
        "a suspended phase alone grants nothing"
    );
    assert!(request(&withheld, Cmd::Cancel).is_err());
}

#[test]
fn a_note_retains_its_opened_snapshot_with_the_chosen_audience_and_bounded() {
    let state = state();
    let note = |text: String, private| {
        request_from(
            &state,
            &state.reply_context(),
            Cmd::Note {
                snapshot: SnapshotId("opened-note-snapshot".into()),
                text,
                private,
            },
        )
    };
    assert!(matches!(
        note("Trap by the door".into(), true),
        Ok(Request::Command {
            command: Command::Annotate {
                anchor: Anchor::State { snapshot },
                audience: Audience::Private,
                category: AnnotationCategory::Note,
                source: ClientSource::User,
                text,
            },
            ..
        }) if text == "Trap by the door" && snapshot.0 == "opened-note-snapshot"
    ));
    assert!(matches!(
        note("shared".into(), false),
        Ok(Request::Command {
            command: Command::Annotate {
                audience: Audience::Actor,
                ..
            },
            ..
        })
    ));
    assert!(note("   ".into(), true).is_err(), "a blank note is refused");
    assert!(note("x".repeat(MAX_NOTE_BYTES + 1), true).is_err());
    assert!(note("x".repeat(MAX_NOTE_BYTES), true).is_ok());
}

#[test]
fn cell_ray_uses_current_disclosed_cell_and_never_turns_a_step_into_a_ray() {
    let initial = state();
    let mut snapshot = initial.reset_snapshot().unwrap();
    std::sync::Arc::make_mut(&mut snapshot.state)
        .observation
        .visible_cells
        .push(CellView {
            object_presentation: None,
            lit: true,
            door: None,
            trap: None,
            material: String::new(),
            key: "visible-cell".into(),
            stairs_up: false,
            stairs_down: false,
            position: Position { x: 4, y: -2, z: 1 },
            wall: false,
            place_hint: false,
            style: None,
            visible_faces: 0,
            face_overrides: Vec::new(),
            asset: None,
        });
    let current = ClientState::from_snapshot(snapshot).unwrap();
    assert_eq!(
        action(
            &current,
            Cmd::Ability("frost_ray".into(), AbilityTarget::Cell([4, -2, 1]))
        ),
        Ok(used(
            "frost_ray",
            AbilityAim::CellRay { offset: [4, -2, 1] }
        ))
    );
    assert!(action(
        &current,
        Cmd::Ability("lunge".into(), AbilityTarget::Cell([4, -2, 1]))
    )
    .is_err());
    assert!(action(
        &initial,
        Cmd::Ability("frost_ray".into(), AbilityTarget::Cell([4, -2, 1]))
    )
    .is_err());
}
