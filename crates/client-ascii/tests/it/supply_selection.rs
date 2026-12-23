use tor_client_ascii::{AimBand, App, Effect, Input, Key};
use tor_client_common::{test_support, ClientState};
use tor_protocol::*;

fn app() -> App {
    let mut view = test_support::observation();
    let mut ability = test_support::ability("mend");
    ability.reach = AbilityReach::SelfOnly;
    ability.target_kind = AbilityTargetKind::SelfOnly;
    ability.cooldown_remaining = 25;
    ability.supply_costs = vec![AbilitySupplyCost {
        supply: "bandage".into(),
        name: "Bandage".into(),
        quantity: 1,
        access: SupplyAccess::CarriedOrGroundTouch,
    }];
    view.combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities = vec![ability];
    view.ground_items.push(GroundItemView {
        presentation: None,
        reachable: false,
        supply_reachable: true,
        position: Position { x: 1, y: 0, z: 0 },
        item: ItemView {
            corpse: None,
            id: super::item_target(4),
            class: ItemClass::Misc,
            quantity: 1,
            appearance: "bandage".into(),
            identified: true,
            identity: "item.misc.fixture".parse().unwrap(),
            knowledge: Default::default(),
            description: String::new(),
            name: "clean bandage".into(),
            asset: None,
            known_currency: None,
            known_supply: Some(SupplyView {
                id: "bandage".into(),
                name: "Bandage".into(),
            }),
        },
    });
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
        "context":{"stream":"fixture-attachment","epoch":"0"},"actor":"1","branch":"test",
        "cursor":{"sequence":"0","tick":"0"},"has_control":true,"intentions":[],
        "history":{"entries":[],"older_before":null},"state":{"snapshot":"fixture-snapshot","wizard_game":false,"revision":"1","observation":view}
    })).unwrap();
    let mut app = App::default();
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.role = AccessRole::Player;
    app.ready();
    app.messages.skip();
    app
}
fn open(app: &mut App) {
    assert_eq!(
        app.input(Input::Key {
            key: Key::Abilities
        }),
        Effect::None
    );
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    assert!(app.supply_selection.is_some());
}
#[test]
fn supply_purposes_keep_ability_details_out_of_the_inline_footprint() {
    // Keep the invocation inline, with only a pointer and tag for ability details;
    // a pending respec should not reserve the full ability payload too.
    let limit = std::mem::size_of::<AbilityInvocation>() + 2 * std::mem::size_of::<usize>();
    assert!(
        std::mem::size_of::<tor_client_ascii::SupplyPurpose>() <= limit,
        "supply purpose exceeds its {limit}-byte inline budget: {}",
        std::mem::size_of::<tor_client_ascii::SupplyPurpose>()
    );
}

#[test]
fn supply_purposes_preserve_the_diagnostic_json_shape() {
    let mut app = app();
    let view = &app.state.as_ref().unwrap().state().observation;
    let expected = serde_json::json!({
        "Ability": {
            "ability": view.combat.as_ref().unwrap().own_stats.as_ref().unwrap().abilities[0],
            "invocation": AbilityInvocation::actor_target(view.self_target),
        }
    });
    open(&mut app);
    assert_eq!(
        serde_json::to_value(&app.supply_selection.as_ref().unwrap().purpose).unwrap(),
        expected
    );
    assert_eq!(
        serde_json::to_value(tor_client_ascii::SupplyPurpose::Respec).unwrap(),
        serde_json::json!("Respec")
    );
}

#[test]
fn phase5_supply_menu_defaults_to_carried_and_never_pays_locally() {
    let mut app = app();
    let before = app.state.as_ref().unwrap().session().clone();
    open(&mut app);
    assert_eq!(app.state.as_ref().unwrap().session().clone(), before);
    assert!(app.supply_rows().join(" ").contains("25 active ticks"));
    assert!(app.supply_rows().join(" ").contains("1 Bandage"));
    assert!(matches!(
        super::request(app.input(Input::Key { key: Key::Enter })),
        Some(Request::Command {
            command: Command::Act {
                action: Action::UseAbility {
                    supplies: SupplySelection::Carried,
                    ..
                },
                ..
            },
            ..
        })
    ));
    assert_eq!(app.state.as_ref().unwrap().session().clone(), before);
}
#[test]
fn phase5_supply_menu_selects_exact_adjacent_ground_and_cancels_cleanly() {
    let mut app = app();
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    let known = view.ground_items[0].item.id;
    let mut twin = view.ground_items[0].clone();
    twin.item.id = super::item_target(5);
    view.ground_items[0].item.knowledge.buc = BucStatus::Uncursed;
    view.ground_items.push(twin);
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();
    open(&mut app);
    let rows = app.supply_rows();
    assert!(rows[2].contains("uncursed clean bandage"), "{rows:?}");
    assert!(
        rows[3].contains(" clean bandage") && !rows[3].contains("uncursed"),
        "{rows:?}"
    );
    assert_eq!(
        app.supply_selection.as_ref().unwrap().candidates[0].item,
        known
    );
    app.input(Input::Key { key: Key::Down });
    app.input(Input::Key { key: Key::Wait });
    assert_eq!(app.supply_selection.as_ref().unwrap().checked.len(), 1);
    assert!(
        matches!(super::request(app.input(Input::Key { key: Key::Enter })), Some(Request::Command { command: Command::Act { action: Action::UseAbility { supplies: SupplySelection::Explicit { items }, .. }, .. }, .. }) if items == vec![SelectedSupply { cost_ordinal: 0, item: super::item_target(4) }])
    );
    let mut app = self::app();
    open(&mut app);
    assert_eq!(app.input(Input::Key { key: Key::Escape }), Effect::None);
    assert!(app.supply_selection.is_none());
    open(&mut app);
    app.disconnect("Disconnected".into());
    assert!(app.supply_selection.is_none());
}

#[test]
fn phase5_supply_picker_bounds_exact_checked_rows_and_clears_on_revision_change() {
    let mut app = app();
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    let source = view.ground_items[0].clone();
    view.ground_items = (1..=33)
        .map(|index| {
            let mut row = source.clone();
            row.item.id = super::item_target(index);
            row
        })
        .collect();
    view.combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities[0]
        .supply_costs[0]
        .quantity = 33;
    app.set_state(ClientState::from_snapshot(snapshot.clone()).unwrap());
    open(&mut app);
    for index in 1..=33 {
        app.selected = index;
        assert_eq!(app.input(Input::Key { key: Key::Wait }), Effect::None);
    }
    assert_eq!(
        app.supply_selection.as_ref().unwrap().checked.len(),
        MAX_SUPPLY_FRAGMENTS
    );
    assert!(app.status.contains("32"));
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    assert!(app.supply_selection.is_some());
    std::sync::Arc::make_mut(&mut snapshot.state).revision += 1;
    std::sync::Arc::make_mut(&mut snapshot.state)
        .snapshot
        .0
        .push_str("-next");
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    assert!(app.supply_selection.is_none());
}

#[test]
fn ray_menu_selects_all_ten_directions_and_preserves_supply_selection_without_targets() {
    for (key, direction) in [
        (Key::Up, Direction::North),
        (Key::Right, Direction::East),
        (Key::Down, Direction::South),
        (Key::Left, Direction::West),
        (Key::NorthEast, Direction::NorthEast),
        (Key::SouthEast, Direction::SouthEast),
        (Key::SouthWest, Direction::SouthWest),
        (Key::NorthWest, Direction::NorthWest),
        (Key::Ascend, Direction::Up),
        (Key::Descend, Direction::Down),
    ] {
        let mut app = app();
        let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
        let mut state = snapshot.state.as_ref().clone();
        let ability = &mut state
            .observation
            .combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities[0];
        ability.target_kind = AbilityTargetKind::DirectionalRay;
        ability.reach = AbilityReach::Sight { range: 6 };
        state.observation.visible_actors.clear();
        snapshot.state = state.into();
        app.set_state(ClientState::from_snapshot(snapshot).unwrap());
        app.ready();
        app.messages.skip();
        let before = app.state.as_ref().unwrap().session().clone();
        assert_eq!(
            app.input(Input::Key {
                key: Key::Abilities
            }),
            Effect::None
        );
        assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
        assert!(app.status.contains("Choose a direction"));
        assert!(app.attack_targets.is_empty());
        assert!(app.supply_selection.is_none());
        assert_eq!(app.input(Input::Key { key }), Effect::None);
        assert!(app.supply_selection.is_some());
        assert!(
            matches!(super::request(app.input(Input::Key { key: Key::Enter })), Some(Request::Command {
            command: Command::Act { action: Action::UseAbility {
                invocation: tor_protocol::AbilityInvocation { aim: tor_protocol::AbilityAim::DirectionalRay { direction: selected }, weapon: tor_protocol::WeaponSelection::Default }, supplies: SupplySelection::Carried, ..
            }, .. }, ..
        }) if selected == direction)
        );
        assert_eq!(app.state.as_ref().unwrap().session().clone(), before);
    }
}

fn with_weapons(mut app: App, permitted: bool) -> App {
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    view.combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities[0]
        .weapon_selection = permitted;
    let slot = test_support::equipment_slot("fixture_wing", "fastened to a wing", true);
    let mut rows = Vec::new();
    for (id, socket, name) in [(80, 0, "primary sword"), (81, 10, "secondary sword")] {
        let mut item = view.ground_items[0].item.clone();
        item.id = super::item_target(id);
        item.class = ItemClass::Weapon;
        if !item.identified {
            item.identity = item.class.unknown_identity();
        }
        item.name = name.into();
        item.identified = false;
        item.identity = item.class.unknown_identity();
        item.known_supply = None;
        view.inventory.push(item.clone());
        rows.push(ItemInteractionView {
            item: item.id,
            slot: Some(slot.clone()),
            equipped_slot: Some(socket),
            known_cursed: None,
            known_protected: None,
            known_projectile_bonus: None,
            known_equipment: None,
            drinkable: false,
            edible: false,
            readable: false,
            zappable: false,
            portable_light: None,
            device_activation: None,
            charges: None,
        });
    }
    view.interactions = Some(InteractionView {
        refused: vec![],
        curse_blocked: vec![],
        identification: None,
        completed: vec![],
        slots: vec![slot; 11],
        preparation: None,
        inventory: rows,
    });
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();
    app.messages.skip();
    app
}
fn select_secondary(app: &mut App) {
    assert_eq!(app.input(Input::Key { key: Key::Tab }), Effect::None);
    assert!(app.weapon_selection.is_some());
    assert!(app.weapon_rows().join(" ").contains("Default primary"));
    assert!(app.weapon_rows().join(" ").contains("socket 10"));
    assert_eq!(app.input(Input::Key { key: Key::Down }), Effect::None);
    assert_eq!(app.input(Input::Key { key: Key::Down }), Effect::None);
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    assert!(app.weapon_selection.is_none());
    assert_eq!(
        app.selected_weapon,
        WeaponSelection::Equipped {
            item: super::item_target(81),
            socket: 10
        }
    );
}
#[test]
fn weapon_picker_preserves_one_exact_action_through_supplies_without_local_payment() {
    let mut app = with_weapons(app(), true);
    let before = app.state.as_ref().unwrap().session().clone();
    assert_eq!(
        app.input(Input::Key {
            key: Key::Abilities
        }),
        Effect::None
    );
    select_secondary(&mut app);
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    assert!(app.supply_selection.is_some());
    assert_eq!(app.input(Input::Key { key: Key::Down }), Effect::None);
    assert_eq!(app.input(Input::Key { key: Key::Wait }), Effect::None);
    let query = app.input(Input::Key { key: Key::Enter });
    let committed = confirm_preview(&mut app, query);
    assert!(matches!(super::request(committed), Some(Request::Command {
        command: Command::Act { action: Action::UseAbility {
            invocation: AbilityInvocation { weapon: WeaponSelection::Equipped { item, socket: 10 }, .. },
            supplies: SupplySelection::Explicit { items }, ..
        }, .. }, ..
    }) if item == super::item_target(81) && items == vec![SelectedSupply { cost_ordinal: 0, item: super::item_target(4) }]));
    assert_eq!(app.state.as_ref().unwrap().session().clone(), before);
    assert_eq!(app.selected_weapon, WeaponSelection::Default);
    assert!(app.supply_selection.is_none());
    assert!(app.weapon_selection.is_none());
}
#[test]
fn weapon_picker_requires_disclosed_permission_and_cancel_retains_default() {
    let mut app = with_weapons(app(), false);
    app.input(Input::Key {
        key: Key::Abilities,
    });
    assert_eq!(app.input(Input::Key { key: Key::Tab }), Effect::None);
    assert!(app.weapon_selection.is_none());
    assert!(app.status.contains("does not select a weapon"));
    app.input(Input::Key { key: Key::Escape });
    let mut app = with_weapons(self::app(), true);
    app.input(Input::Key {
        key: Key::Abilities,
    });
    app.input(Input::Key { key: Key::Tab });
    app.input(Input::Key { key: Key::Down });
    assert_eq!(app.input(Input::Key { key: Key::Escape }), Effect::None);
    assert_eq!(app.selected_weapon, WeaponSelection::Default);
    assert!(app.weapon_selection.is_none());
    app.input(Input::Key { key: Key::Enter });
    assert!(matches!(
        super::request(app.input(Input::Key { key: Key::Enter })),
        Some(Request::Command {
            command: Command::Act {
                action: Action::UseAbility {
                    invocation: AbilityInvocation {
                        weapon: WeaponSelection::Default,
                        ..
                    },
                    ..
                },
                ..
            },
            ..
        })
    ));
}
#[test]
fn weapon_selection_rejects_disappeared_or_moved_items_and_clears_on_new_observation() {
    let mut app = with_weapons(app(), true);
    app.input(Input::Key {
        key: Key::Abilities,
    });
    select_secondary(&mut app);
    app.input(Input::Key { key: Key::Enter });
    assert!(app.supply_selection.is_some());
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    std::sync::Arc::make_mut(&mut snapshot.state)
        .observation
        .interactions
        .as_mut()
        .unwrap()
        .inventory[1]
        .equipped_slot = Some(1);
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    assert!(app.status.contains("no longer equipped"));
    assert!(
        app.supply_selection.is_some(),
        "failed confirmation stays local"
    );
    let mut app = with_weapons(self::app(), true);
    app.input(Input::Key {
        key: Key::Abilities,
    });
    app.input(Input::Key { key: Key::Tab });
    app.input(Input::Key { key: Key::Down });
    app.input(Input::Key { key: Key::Down });
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let observation = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    let removed = observation.inventory.pop().unwrap().id;
    observation
        .interactions
        .as_mut()
        .unwrap()
        .inventory
        .retain(|row| row.item != removed);
    app.set_state(ClientState::from_snapshot(snapshot.clone()).unwrap());
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    assert!(app.weapon_selection.is_some());
    assert_eq!(app.selected_weapon, WeaponSelection::Default);
    std::sync::Arc::make_mut(&mut snapshot.state).revision += 1;
    std::sync::Arc::make_mut(&mut snapshot.state)
        .snapshot
        .0
        .push_str("-next");
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    assert!(app.weapon_selection.is_none());
    assert!(app.ability_choices.is_empty());
    assert!(app.status.contains("choose your weapon again"));
}

#[test]
fn ordinary_attack_picker_emits_only_selected_or_default_weapon_action() {
    for explicit in [false, true] {
        let mut app = with_weapons(app(), true);
        let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
        std::sync::Arc::make_mut(&mut snapshot.state)
            .observation
            .combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities = vec![test_support::ability("basic_melee")];
        let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
        for item in &mut view.inventory {
            item.name = "sword".into();
            if item.id == super::item_target(81) {
                item.knowledge.enchantments.hit = Some(0);
                item.knowledge.enchantments.damage = Some(0);
            }
        }
        app.set_state(ClientState::from_snapshot(snapshot).unwrap());
        let before = app.state.as_ref().unwrap().session().clone();
        assert_eq!(app.input(Input::Key { key: Key::Attack }), Effect::None);
        if explicit {
            select_secondary(&mut app);
            assert!(app.status.contains(" with +0 sword?"), "{}", app.status);
            app.input(Input::Key { key: Key::Tab });
            let rows = app.weapon_rows();
            assert!(
                rows[1].contains(" sword (") && !rows[1].contains("+0"),
                "{rows:?}"
            );
            assert!(
                rows[2].contains("+0 sword (") && rows[2].contains("socket 10"),
                "{rows:?}"
            );
            app.input(Input::Key { key: Key::Escape });
            assert_eq!(
                app.selected_weapon,
                WeaponSelection::Equipped {
                    item: super::item_target(81),
                    socket: 10
                }
            );
        }
        let expected = if explicit {
            WeaponSelection::Equipped {
                item: super::item_target(81),
                socket: 10,
            }
        } else {
            WeaponSelection::Default
        };
        let effect = app.input(Input::Key { key: Key::Enter });
        let effect = if explicit {
            confirm_preview(&mut app, effect)
        } else {
            effect
        };
        assert!(matches!(super::request(effect), Some(Request::Command {
            command: Command::Act { action: Action::UseAbility { id, invocation: AbilityInvocation { weapon, .. }, supplies: SupplySelection::Carried }, .. }, ..
        }) if id == "basic_melee" && weapon == expected));
        assert_eq!(app.state.as_ref().unwrap().session().clone(), before);
        assert!(app.attack_targets.is_empty());
        assert_eq!(app.selected_weapon, WeaponSelection::Default);
    }
}

fn preview_reply(effect: Effect) -> AbilityWeaponPreview {
    let Some(Request::Command {
        command:
            Command::PreviewAbilityWeapon {
                ability,
                invocation,
                supplies,
                ..
            },
        ..
    }) = super::request(effect)
    else {
        panic!("query before action")
    };
    AbilityWeaponPreview {
        ability,
        invocation,
        supplies,
        phase: AbilityWeaponPreviewPhase::Fresh,
        cost: Some(DiagnosticCostBundle {
            stamina: None,
            focus: Some(DiagnosticCost {
                resource: test_support::content("focus"),
                start: 0,
                resolution: 2,
            }),
            mana: Some(DiagnosticCost {
                resource: test_support::content("mana"),
                start: 1,
                resolution: 2,
            }),
        }),
        preparation: 300,
        recovery: 100,
    }
}
fn confirm_preview(app: &mut App, effect: Effect) -> Effect {
    let preview = preview_reply(effect);
    assert!(app.weapon_confirmation.is_some());
    app.bind_weapon_preview("preview").unwrap();
    assert_eq!(
        app.input(Input::Key { key: Key::Enter }),
        Effect::None,
        "waiting cannot commit"
    );
    let context = app.state.as_ref().unwrap().reply_context();
    app.show_weapon_preview(&context, "preview", &preview)
        .unwrap();
    app.ready();
    let rows = app.weapon_preview_rows().join(" ");
    assert!(rows.contains("Time to next strike: 300 ticks"));
    assert!(rows.contains("Mana"));
    assert!(rows.contains("Focus"));
    app.input(Input::Key { key: Key::Enter })
}
#[test]
fn selected_preview_cancellation_mismatch_and_staleness_never_commit() {
    for failure in 0..4 {
        let mut app = with_weapons(app(), true);
        app.input(Input::Key {
            key: Key::Abilities,
        });
        select_secondary(&mut app);
        app.input(Input::Key { key: Key::Enter });
        let effect = app.input(Input::Key { key: Key::Enter });
        let mut response = preview_reply(effect);
        app.bind_weapon_preview("preview").unwrap();
        let context = app.state.as_ref().unwrap().reply_context();
        if failure == 0 {
            response.invocation.weapon = WeaponSelection::Default;
            assert!(app
                .show_weapon_preview(&context, "preview", &response)
                .is_err());
            app.ready();
            assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
        } else {
            app.show_weapon_preview(&context, "preview", &response)
                .unwrap();
            app.ready();
            if failure == 1 {
                assert_eq!(app.input(Input::Key { key: Key::Escape }), Effect::None);
            } else {
                let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
                if failure == 2 {
                    std::sync::Arc::make_mut(&mut snapshot.state).revision += 1;
                    std::sync::Arc::make_mut(&mut snapshot.state)
                        .snapshot
                        .0
                        .push_str("-next");
                } else {
                    snapshot.has_control = false;
                    snapshot.readiness.admission = false;
                }
                app.set_state(ClientState::from_snapshot(snapshot).unwrap());
            }
            assert!(app.weapon_confirmation.is_none());
            assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
        }
    }
}

#[test]
fn projectile_menu_queries_without_bogus_target_or_direction_selection() {
    let mut app = app();
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    let ability = &mut view
        .combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities[0];
    ability.target_kind = AbilityTargetKind::DirectionalProjectile;
    ability.reach = AbilityReach::Projectile;
    ability.weapon_selection = false;
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();
    app.messages.skip();
    let before = app.state.as_ref().unwrap().session().clone();
    assert_eq!(
        app.input(Input::Key {
            key: Key::Abilities
        }),
        Effect::None
    );
    assert!(matches!(
        super::request(app.input(Input::Key { key: Key::Enter })),
        Some(Request::Command {
            command: Command::ProjectileChoices {
                query: ProjectileChoiceQuery {
                    phase: ProjectileChoicePhase::Sources {},
                    offset: 0,
                    ..
                },
                ..
            },
            ..
        })
    ));
    assert!(app.projectile_selection.is_some());
    assert!(app.attack_targets.is_empty());
    assert!(app.selected_ability.is_none());
    assert!(app.supply_selection.is_none());
    assert_eq!(app.state.as_ref().unwrap().session().clone(), before);
}

fn projectile_app() -> App {
    let mut app = with_weapons(app(), false);
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    let ability = &mut view
        .combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities[0];
    ability.target_kind = AbilityTargetKind::DirectionalProjectile;
    ability.reach = AbilityReach::Projectile;
    ability.supply_costs.clear();
    for item in &mut view.inventory {
        item.identified = true;
        item.identity = format!("{}.fixture", item.class.identity_family())
            .parse()
            .unwrap();
    }
    view.interactions.as_mut().unwrap().inventory[0].equipped_slot = None;
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();
    app.messages.skip();
    app
}
fn projectile_query(effect: Effect) -> ProjectileChoiceQuery {
    let Some(Request::Command {
        command: Command::ProjectileChoices { query, .. },
        ..
    }) = super::request(effect)
    else {
        panic!("read-only projectile choice query")
    };
    query
}
fn projectile_open(app: &mut App) -> ProjectileChoiceQuery {
    app.input(Input::Key {
        key: Key::Abilities,
    });
    projectile_query(app.input(Input::Key { key: Key::Enter }))
}
fn projectile_reply(
    app: &mut App,
    query: ProjectileChoiceQuery,
    choices: Vec<ProjectileChoice>,
    next_offset: Option<u32>,
    id: &str,
) {
    app.bind_projectile_request(id).unwrap();
    let context = app.state.as_ref().unwrap().reply_context();
    app.show_projectile_choices(
        &context,
        id,
        &ProjectileChoicePage {
            query,
            choices,
            next_offset,
        },
    )
    .unwrap();
    app.ready();
}
fn projectile_throw() -> ProjectileChoice {
    ProjectileChoice::Throw {
        source: ThrownSourceSelection::Carried {
            item: super::item_target(80),
            socket: 0,
        },
    }
}
#[test]
fn projectile_prompt_keeps_the_selected_items_disclosed_name() {
    let mut app = projectile_app();
    let mut state = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let view = &mut std::sync::Arc::make_mut(&mut state.state).observation;
    let weapon = view
        .inventory
        .iter_mut()
        .find(|i| i.id == super::item_target(80))
        .unwrap();
    weapon.knowledge.buc = BucStatus::Uncursed;
    weapon.knowledge.enchantments.hit = Some(0);
    weapon.knowledge.enchantments.damage = Some(2);
    app.set_state(ClientState::from_snapshot(state).unwrap());
    app.ready();

    let query = projectile_open(&mut app);
    projectile_reply(&mut app, query, vec![projectile_throw()], None, "source");
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    let prompt = app.projectile_prompt().expect("throw aim prompt");
    assert!(prompt.contains("uncursed"), "{prompt}");
    assert!(prompt.contains("+0"), "{prompt}");
    assert!(prompt.contains("+2"), "{prompt}");
}

#[test]
fn projectile_throw_shows_server_terms_before_one_confirmed_exact_action() {
    let mut app = projectile_app();
    let before = app.state.as_ref().unwrap().session().clone();
    let query = projectile_open(&mut app);
    assert_eq!(
        app.input(Input::Key { key: Key::Enter }),
        Effect::None,
        "cannot select before reply"
    );
    projectile_reply(&mut app, query, vec![projectile_throw()], None, "sources");
    assert!(app.projectile_rows().join(" ").contains("primary sword"));
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    let preview = preview_reply(app.input(Input::Key {
        key: Key::NorthEast,
    }));
    assert_eq!(
        preview.invocation,
        AbilityInvocation::directional_projectile(
            Direction::NorthEast,
            ProjectileDeliverySelection::Throw {
                source: ThrownSourceSelection::Carried {
                    item: super::item_target(80),
                    socket: 0
                }
            }
        )
    );
    assert_eq!(preview.supplies, SupplySelection::Carried);
    assert_eq!(
        app.input(Input::Key { key: Key::Enter }),
        Effect::None,
        "cannot confirm before preview reply"
    );
    app.bind_weapon_preview("terms").unwrap();
    let context = app.state.as_ref().unwrap().reply_context();
    app.show_weapon_preview(&context, "terms", &preview)
        .unwrap();
    app.ready();
    let rows = app.weapon_preview_rows().join(" ");
    assert!(rows.contains("300 ticks"));
    assert!(rows.contains("100 ticks"));
    assert!(rows.contains("Focus"));
    assert!(rows.contains("Mana"));
    let Some(Request::Command {
        command: Command::Act { action, .. },
        ..
    }) = super::request(app.input(Input::Key { key: Key::Enter }))
    else {
        panic!("one confirmed action")
    };
    assert_eq!(
        action,
        Action::UseAbility {
            id: preview.ability,
            invocation: preview.invocation,
            supplies: preview.supplies
        }
    );
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    assert!(app.weapon_confirmation.is_none());
    assert_eq!(app.state.as_ref().unwrap().session().clone(), before);
}
#[test]
fn projectile_launch_queries_exact_launcher_ammunition_then_direction_and_preview() {
    let mut app = projectile_app();
    let launcher = EquippedProjectileWeapon {
        item: super::item_target(81),
        socket: 10,
    };
    let query = projectile_open(&mut app);
    projectile_reply(
        &mut app,
        query,
        vec![ProjectileChoice::Launcher { launcher }],
        None,
        "launcher",
    );
    let query = projectile_query(app.input(Input::Key { key: Key::Enter }));
    assert_eq!(query.phase, ProjectileChoicePhase::Ammunition { launcher });
    assert_eq!(query.offset, 0);
    projectile_reply(
        &mut app,
        query,
        vec![ProjectileChoice::Ammunition {
            item: super::item_target(80),
        }],
        None,
        "ammo",
    );
    assert_eq!(app.continue_fire(), Effect::None);
    let preview = preview_reply(app.input(Input::Key { key: Key::Ascend }));
    assert_eq!(
        preview.invocation,
        AbilityInvocation::directional_projectile(
            Direction::Up,
            ProjectileDeliverySelection::Launch {
                launcher,
                ammunition: super::item_target(80)
            }
        )
    );
    assert_eq!(app.input(Input::Key { key: Key::Escape }), Effect::None);
    assert!(app.weapon_confirmation.is_none());
}
fn launch_app() -> App {
    let mut app = projectile_app();
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let ability = &mut std::sync::Arc::make_mut(&mut snapshot.state)
        .observation
        .combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities[0];
    ability.id = "test.launch".into();
    ability.name = "Launch".into();
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();
    app
}

#[test]
fn launch_auto_quivers_a_sole_stack_even_before_a_trailing_empty_page() {
    let mut app = launch_app();
    let launcher = EquippedProjectileWeapon {
        item: super::item_target(81),
        socket: 10,
    };
    let ammo = super::item_target(80);
    let sources = projectile_open(&mut app);
    projectile_reply(
        &mut app,
        sources,
        vec![ProjectileChoice::Launcher { launcher }],
        None,
        "source",
    );
    let first = projectile_query(app.input(Input::Key { key: Key::Enter }));
    projectile_reply(
        &mut app,
        first.clone(),
        vec![ProjectileChoice::Ammunition { item: ammo }],
        Some(128),
        "ammo",
    );
    let second = projectile_query(app.continue_fire());
    assert_eq!(second.offset, 128);
    assert!(app.projectile_prompt().is_none());
    projectile_reply(&mut app, second, vec![], None, "trailing empty page");
    assert_eq!(projectile_query(app.continue_fire()), first);
    projectile_reply(
        &mut app,
        first,
        vec![ProjectileChoice::Ammunition { item: ammo }],
        Some(128),
        "returned ammo",
    );
    assert_eq!(app.continue_fire(), Effect::None);
    assert!(app.projectile_prompt().is_some());
}

#[test]
fn fire_auto_selects_the_sole_launcher_and_direction_submits_once() {
    let mut app = launch_app();
    let launcher = EquippedProjectileWeapon {
        item: super::item_target(81),
        socket: 10,
    };
    let ammo = super::item_target(80);
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    let item = view
        .inventory
        .iter_mut()
        .find(|item| item.id == ammo)
        .unwrap();
    item.knowledge.buc = BucStatus::Uncursed;
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();
    let query = projectile_query(app.input(Input::Key { key: Key::Fire }));
    projectile_reply(
        &mut app,
        query,
        vec![ProjectileChoice::Launcher { launcher }],
        None,
        "source",
    );
    let query = projectile_query(app.continue_fire());
    assert_eq!(query.phase, ProjectileChoicePhase::Ammunition { launcher });
    projectile_reply(
        &mut app,
        query,
        vec![ProjectileChoice::Ammunition { item: ammo }],
        None,
        "ammo",
    );
    assert_eq!(app.continue_fire(), Effect::None);
    assert_eq!(
        app.quiver_notice(),
        Some("You quiver the uncursed primary sword.")
    );
    let effect = app.input(Input::Key {
        key: Key::NorthEast,
    });
    let Some(Request::Command {
        command: Command::Act { action },
        ..
    }) = super::request(effect)
    else {
        panic!("direction should send a single paid action, not a preview");
    };
    assert!(
        matches!(action, Action::UseAbility { invocation, .. } if invocation ==
        AbilityInvocation::directional_projectile(Direction::NorthEast,
            ProjectileDeliverySelection::Launch { launcher, ammunition: ammo }))
    );
    assert!(app.weapon_confirmation.is_none());
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
}

#[test]
fn cell_aim_period_and_enter_submit_one_off_axis_action() {
    for confirm in [Key::Period, Key::Enter] {
        assert_cell_aim_confirms_with(confirm);
    }
}

fn assert_cell_aim_confirms_with(confirm: Key) {
    let mut app = launch_app();
    let launcher = EquippedProjectileWeapon {
        item: super::item_target(81),
        socket: 10,
    };
    let ammo = super::item_target(80);
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    view.known_item_uses = vec![KnownItemUse {
        item: launcher.item,
        identifies: vec![],
        throw_range: None,
        launch_range: Some(ProjectileRangeView {
            short_cells: 2,
            long_cells: 4,
        }),
    }];
    view.visible_cells = (1..=5)
        .filter(|x| *x != 4)
        .map(|x| CellView {
            position: Position { x, y: -1, z: 0 },
            object_presentation: None,
            lit: true,
            door: None,
            trap: None,
            material: String::new(),
            key: format!("aim-cell-{x}"),
            stairs_up: false,
            stairs_down: false,
            wall: false,
            place_hint: false,
            style: None,
            visible_faces: 0,
            face_overrides: Vec::new(),
            asset: None,
        })
        .collect();
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();

    let query = projectile_query(app.input(Input::Key { key: Key::Fire }));
    projectile_reply(
        &mut app,
        query,
        vec![ProjectileChoice::Launcher { launcher }],
        None,
        "source",
    );
    let query = projectile_query(app.continue_fire());
    projectile_reply(
        &mut app,
        query,
        vec![ProjectileChoice::Ammunition { item: ammo }],
        None,
        "ammo",
    );
    assert_eq!(app.continue_fire(), Effect::None);
    assert_eq!(app.input(Input::Key { key: Key::Tab }), Effect::None);
    let press = |app: &mut App, key| app.input(Input::Key { key });
    assert_eq!(app.projectile_cursor().unwrap().1, AimBand::Origin);
    for (key, band) in [
        (Key::NorthEast, AimBand::Short),
        (Key::Right, AimBand::Short), // last short cell
        (Key::Right, AimBand::Long),  // first long cell
        (Key::Right, AimBand::Hidden),
        (Key::Right, AimBand::Outside), // first out-of-range cell, even though visible
    ] {
        assert_eq!(
            press(&mut app, key),
            Effect::None,
            "moving the cursor is free"
        );
        assert_eq!(app.projectile_cursor().unwrap().1, band);
    }
    assert_eq!(
        press(&mut app, confirm),
        Effect::None,
        "red cursor cannot fire"
    );
    assert_eq!(press(&mut app, Key::Left), Effect::None);
    assert_eq!(
        press(&mut app, confirm),
        Effect::None,
        "hidden cells cannot fire"
    );
    for _ in 0..2 {
        assert_eq!(press(&mut app, Key::Left), Effect::None);
    }
    assert_eq!(
        press(&mut app, Key::Wait),
        Effect::None,
        "Space cannot fire"
    );
    assert!(app.projectile_cursor().is_some());
    let Some(Request::Command {
        command: Command::Act { action },
        ..
    }) = super::request(app.input(Input::Key { key: confirm }))
    else {
        panic!("{confirm:?} should submit the selected square without confirmation");
    };
    assert!(
        matches!(action, Action::UseAbility { invocation, .. } if invocation ==
        AbilityInvocation::cell_projectile([2, -1, 0],
            ProjectileDeliverySelection::Launch { launcher, ammunition: ammo }))
    );
    assert!(app.weapon_confirmation.is_none());
    assert!(app.projectile_cursor().is_none());
    assert_eq!(
        app.input(Input::Key { key: confirm }),
        Effect::None,
        "confirmation does not queue twice"
    );
}

#[test]
fn quick_fire_checks_each_server_page_and_reuses_only_offered_quiver_ammunition() {
    let mut app = launch_app();
    let launcher = EquippedProjectileWeapon {
        item: super::item_target(81),
        socket: 10,
    };
    let preferred = super::item_target(80);
    let arm = |app: &mut App, key, tag: &str| {
        let query = projectile_query(app.input(Input::Key { key }));
        projectile_reply(
            app,
            query,
            vec![ProjectileChoice::Launcher { launcher }],
            Some(128),
            &format!("{tag}-source"),
        );
        let query = projectile_query(app.continue_fire());
        assert_eq!(query.offset, 128);
        projectile_reply(app, query, vec![], None, &format!("{tag}-empty-source"));
        let query = projectile_query(app.continue_fire());
        assert_eq!(query.phase, ProjectileChoicePhase::Ammunition { launcher });
        assert_eq!(query.offset, 0);
        query
    };
    let query = arm(&mut app, Key::Quiver, "quiver");
    projectile_reply(
        &mut app,
        query,
        vec![ProjectileChoice::Ammunition { item: preferred }],
        None,
        "preferred",
    );
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    assert!(app.projectile_selection.is_none());

    let query = arm(&mut app, Key::Fire, "matched");
    projectile_reply(&mut app, query, vec![], Some(128), "empty-ammo");
    let query = projectile_query(app.continue_fire());
    assert_eq!(query.offset, 128);
    projectile_reply(
        &mut app,
        query,
        vec![ProjectileChoice::Ammunition { item: preferred }],
        None,
        "paged-preferred",
    );
    assert_eq!(app.continue_fire(), Effect::None);
    assert!(app.projectile_prompt().is_some());
    assert_eq!(app.input(Input::Key { key: Key::Escape }), Effect::None);

    let first = arm(&mut app, Key::Fire, "unmatched");
    projectile_reply(&mut app, first.clone(), vec![], Some(128), "no-ammo-1");
    let second = projectile_query(app.continue_fire());
    projectile_reply(&mut app, second, vec![], None, "no-ammo-2");
    assert_eq!(app.continue_fire(), Effect::None);
    assert!(app.projectile_prompt().is_none());
    assert!(app.projectile_selection.is_none());
    assert_eq!(app.status, "No compatible ammunition for this launcher.");
}

#[test]
fn distinct_ammo_stacks_split_across_pages_keep_the_explicit_picker() {
    let mut app = launch_app();
    let launcher = EquippedProjectileWeapon {
        item: super::item_target(81),
        socket: 10,
    };
    let first_stack = super::item_target(80);
    let second_stack = super::item_target(82);
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    let original = view
        .inventory
        .iter_mut()
        .find(|item| item.id == first_stack)
        .unwrap();
    let mut spare = original.clone();
    original.name = "arrow".into();
    original.knowledge.enchantments.hit = Some(0);
    original.knowledge.enchantments.damage = Some(0);
    spare.id = second_stack;
    spare.name = original.name.clone();
    view.inventory.push(spare);
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();

    let sources = projectile_query(app.input(Input::Key { key: Key::Fire }));
    projectile_reply(
        &mut app,
        sources,
        vec![ProjectileChoice::Launcher { launcher }],
        None,
        "source",
    );
    let first = projectile_query(app.continue_fire());
    let original_page = vec![ProjectileChoice::Ammunition { item: first_stack }];
    projectile_reply(
        &mut app,
        first.clone(),
        original_page.clone(),
        Some(128),
        "first",
    );
    let rows = app.projectile_rows();
    assert!(rows.iter().any(|row| row.contains("+0 arrow")), "{rows:?}");
    assert_eq!(
        app.input(Input::Key { key: Key::Enter }),
        Effect::None,
        "do not pick while scanning"
    );
    let second = projectile_query(app.continue_fire());
    let later_page = vec![ProjectileChoice::Ammunition { item: second_stack }];
    projectile_reply(&mut app, second.clone(), later_page.clone(), None, "second");
    assert_eq!(projectile_query(app.continue_fire()), first);
    projectile_reply(&mut app, first, original_page, Some(128), "return");
    assert_eq!(app.continue_fire(), Effect::None);
    assert!(app.projectile_prompt().is_none());
    assert!(app.quiver_notice().is_none());
    assert_eq!(
        projectile_query(app.input(Input::Key { key: Key::Right })),
        second
    );
    projectile_reply(&mut app, second, later_page, None, "user next");
    let rows = app.projectile_rows();
    assert!(rows.iter().any(|row| row.ends_with(" arrow")), "{rows:?}");
    assert!(!rows.iter().any(|row| row.contains("+0")), "{rows:?}");
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    let direction = Direction::NorthEast;
    let effect = app.input(Input::Key {
        key: Key::NorthEast,
    });
    assert!(matches!(
        super::request(effect),
        Some(Request::Command { command: Command::Act { action: Action::UseAbility { invocation, .. } }, .. })
        if invocation == AbilityInvocation::directional_projectile(
            direction, ProjectileDeliverySelection::Launch { launcher, ammunition: second_stack }
        )
    ));
    assert!(
        app.quiver_notice().is_none(),
        "manual choice is not an automatic change"
    );
}

#[test]
fn fire_uses_server_source_pages_and_falls_back_once() {
    let mut app = projectile_app();
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let stats = std::sync::Arc::make_mut(&mut snapshot.state)
        .observation
        .combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap();
    let mut launch = stats.abilities[0].clone();
    launch.id = "test.launch".into();
    launch.name = "Launch".into();
    let mut throw = launch.clone();
    throw.id = "test.throw".into();
    throw.name = "Throw".into();
    stats.abilities = vec![launch, throw];
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();

    let launch = projectile_query(app.input(Input::Key { key: Key::Fire }));
    assert_eq!(launch.ability, "test.launch");
    assert_eq!(app.continue_fire(), Effect::None);
    projectile_reply(&mut app, launch.clone(), vec![], None, "empty launch");
    let throw = projectile_query(app.continue_fire());
    assert_eq!(throw.ability, "test.throw");
    projectile_reply(&mut app, throw, vec![], None, "empty throw");
    assert_eq!(app.continue_fire(), Effect::None);

    assert_eq!(
        projectile_query(app.input(Input::Key { key: Key::Tab })),
        launch
    );
    projectile_reply(&mut app, launch, vec![], None, "manual launch");
    assert_eq!(app.continue_fire(), Effect::None);
    app.input(Input::Key { key: Key::Enter });
    assert!(app.projectile_selection.is_none());
}

#[test]
fn enter_dismisses_a_projectile_picker_with_no_choices_or_other_pages() {
    let mut app = projectile_app();
    let query = projectile_open(&mut app);
    projectile_reply(&mut app, query, vec![], None, "empty");
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    assert!(app.projectile_selection.is_none());
}

#[test]
fn projectile_empty_pages_are_navigable_and_cancelled_replies_never_reopen() {
    let mut app = projectile_app();
    let query = projectile_open(&mut app);
    projectile_reply(&mut app, query.clone(), vec![], Some(128), "empty");
    assert!(app
        .projectile_rows()
        .join(" ")
        .contains("Right: more choices"));
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    let next = projectile_query(app.input(Input::Key { key: Key::Right }));
    assert_eq!(next.offset, 128);
    projectile_reply(&mut app, next, vec![projectile_throw()], None, "next");
    let previous = projectile_query(app.input(Input::Key { key: Key::Left }));
    assert_eq!(previous, query);
    app.input(Input::Key { key: Key::Escape });
    assert!(app.projectile_selection.is_none());
    let context = app.state.as_ref().unwrap().reply_context();
    app.bind_projectile_request("late").unwrap();
    app.show_projectile_choices(
        &context,
        "late",
        &ProjectileChoicePage {
            query,
            choices: vec![projectile_throw()],
            next_offset: None,
        },
    )
    .unwrap();
    assert!(app.projectile_selection.is_none());
}
#[test]
fn projectile_observation_equipment_control_and_ability_changes_clear_selection_and_preview() {
    for phase in 0..3 {
        for change in 0..7 {
            let mut app = projectile_app();
            let query = projectile_open(&mut app);
            if phase > 0 {
                projectile_reply(&mut app, query, vec![projectile_throw()], None, "source");
                app.input(Input::Key { key: Key::Enter });
            }
            if phase > 1 {
                let preview = preview_reply(app.input(Input::Key { key: Key::Up }));
                app.bind_weapon_preview("terms").unwrap();
                let context = app.state.as_ref().unwrap().reply_context();
                app.show_weapon_preview(&context, "terms", &preview)
                    .unwrap();
                app.ready();
            }
            let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
            match change {
                0 => {
                    snapshot.has_control = false;
                    snapshot.readiness.admission = false;
                }
                1 => snapshot.branch.0.push('x'),
                2 => snapshot.context.epoch += 1,
                3 => {
                    let state = std::sync::Arc::make_mut(&mut snapshot.state);
                    state.revision += 1;
                    state.snapshot.0.push_str("-next");
                }
                4 => {
                    let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
                    view.inventory
                        .retain(|item| item.id != super::item_target(80));
                    view.interactions
                        .as_mut()
                        .unwrap()
                        .inventory
                        .retain(|row| row.item != super::item_target(80));
                }
                5 => {
                    std::sync::Arc::make_mut(&mut snapshot.state)
                        .observation
                        .interactions
                        .as_mut()
                        .unwrap()
                        .inventory[0]
                        .equipped_slot = Some(0)
                }
                _ => std::sync::Arc::make_mut(&mut snapshot.state)
                    .observation
                    .combat
                    .as_mut()
                    .unwrap()
                    .own_stats
                    .as_mut()
                    .unwrap()
                    .abilities
                    .clear(),
            }
            app.set_state(ClientState::from_snapshot(snapshot).unwrap());
            app.ready();
            assert!(
                app.projectile_selection.is_none(),
                "phase {phase}, change {change}"
            );
            assert!(app.weapon_confirmation.is_none());
            assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
        }
    }
}

#[test]
fn ray_cell_click_preserves_exact_offset_and_cancellation() {
    let mut app = app();
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    let ability = &mut view
        .combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities[0];
    ability.target_kind = AbilityTargetKind::DirectionalRay;
    ability.reach = AbilityReach::Sight { range: 6 };
    ability.supply_costs.clear();
    ability.cooldown_remaining = 0;
    view.visible_cells.push(CellView {
        object_presentation: None,
        lit: true,
        door: None,
        trap: None,
        material: String::new(),
        key: "cell-4-2".into(),
        stairs_up: false,
        stairs_down: false,
        position: Position { x: 4, y: -2, z: 0 },
        wall: false,
        place_hint: false,
        style: None,
        visible_faces: 0,
        face_overrides: Vec::new(),
        asset: None,
    });
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();
    app.messages.skip();
    app.input(Input::Key {
        key: Key::Abilities,
    });
    app.input(Input::Key { key: Key::Enter });
    app.input(Input::Key { key: Key::Escape });
    assert!(app.selected_ability.is_none());
    app.input(Input::Key {
        key: Key::Abilities,
    });
    app.input(Input::Key { key: Key::Enter });
    let effect = app.input(Input::Click {
        x: 33 + (31 + 4) * 18 + 9,
        y: 92 + (16 - 2) * 18 + 9,
    });
    assert!(matches!(
        super::request(effect),
        Some(Request::Command {
            command: Command::Act {
                action: Action::UseAbility {
                    invocation: AbilityInvocation {
                        aim: AbilityAim::CellRay { offset: [4, -2, 0] },
                        ..
                    },
                    ..
                }
            },
            ..
        })
    ));
}

fn elevated_launch(
    actors: &[(i32, i32, i32)],
    range: Option<u32>,
) -> (App, ProjectileDeliverySelection) {
    let mut app = launch_app();
    let launcher = EquippedProjectileWeapon {
        item: super::item_target(81),
        socket: 10,
    };
    let ammo = super::item_target(80);
    let mut snapshot = app.state.as_ref().unwrap().reset_snapshot().unwrap();
    let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    view.known_item_uses = range
        .map(|long_cells| KnownItemUse {
            item: launcher.item,
            identifies: vec![],
            throw_range: None,
            launch_range: Some(ProjectileRangeView {
                short_cells: 2,
                long_cells,
            }),
        })
        .into_iter()
        .collect();
    view.visible_actors.clear();
    for (index, &(x, y, z)) in actors.iter().enumerate() {
        view.visible_actors.push(ActorView {
            airborne: false,
            id: super::actor_target(index as u64 + 50),
            position: Position { x, y, z },
            name: "kestrel".into(),
            description: String::new(),
            gender: None,
            appearance_seed: None,
            asset: None,
            worn: vec![],
        });
    }
    for (index, (x, y, z)) in [(1, 0, 0), (2, 0, 1), (3, 0, 0), (4, 0, 0)]
        .into_iter()
        .enumerate()
    {
        view.visible_cells.push(CellView {
            position: Position { x, y, z },
            object_presentation: None,
            lit: true,
            door: None,
            trap: None,
            material: String::new(),
            key: format!("elevated-aim-{index}"),
            stairs_up: false,
            stairs_down: false,
            wall: false,
            place_hint: false,
            style: None,
            visible_faces: 0,
            face_overrides: vec![],
            asset: None,
        });
    }
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.ready();
    let query = projectile_query(app.input(Input::Key { key: Key::Fire }));
    projectile_reply(
        &mut app,
        query,
        vec![ProjectileChoice::Launcher { launcher }],
        None,
        "source",
    );
    let query = projectile_query(app.continue_fire());
    projectile_reply(
        &mut app,
        query,
        vec![ProjectileChoice::Ammunition { item: ammo }],
        None,
        "ammo",
    );
    assert_eq!(app.continue_fire(), Effect::None);
    (
        app,
        ProjectileDeliverySelection::Launch {
            launcher,
            ammunition: ammo,
        },
    )
}

fn sent_invocation(effect: Effect) -> AbilityInvocation {
    let Some(Request::Command {
        command: Command::Act {
            action: Action::UseAbility { invocation, .. },
        },
        ..
    }) = super::request(effect)
    else {
        panic!("A single fixed projectile action must be submitted");
    };
    invocation
}

#[test]
fn elevated_direction_aims_at_nearest_disclosed_body_without_locking_on() {
    let (mut app, delivery) = elevated_launch(&[(4, 0, 2), (2, 0, 1), (1, -1, 2)], Some(5));
    assert_eq!(
        sent_invocation(app.input(Input::Key { key: Key::Right })),
        AbilityInvocation::cell_projectile([2, 0, 1], delivery)
    );
    let (mut app, delivery) = elevated_launch(&[(1, -1, 2), (1, 0, 0), (2, 0, 1)], Some(5));
    assert_eq!(
        sent_invocation(app.input(Input::Key { key: Key::Right })),
        AbilityInvocation::directional_projectile(Direction::East, delivery)
    );
    for (actors, range) in [(&[(1, -1, 2)][..], Some(5)), (&[(2, 0, 1)][..], None)] {
        let (mut app, delivery) = elevated_launch(actors, range);
        assert_eq!(
            sent_invocation(app.input(Input::Key { key: Key::Right })),
            AbilityInvocation::directional_projectile(Direction::East, delivery)
        );
    }
    let (mut app, _) = elevated_launch(&[(4, 0, 2)], Some(3));
    assert_eq!(app.input(Input::Key { key: Key::Right }), Effect::None);
    assert!(app.projectile_prompt().is_some());
}

#[test]
fn elevated_cursor_and_click_select_the_drawn_body_but_empty_columns_aim_level() {
    for (steps, expected) in [(2, [2, 0, 1]), (3, [3, 0, 0])] {
        let (mut app, delivery) = elevated_launch(&[(2, 0, 1)], Some(5));
        assert_eq!(app.input(Input::Key { key: Key::Tab }), Effect::None);
        for _ in 0..steps {
            assert_eq!(app.input(Input::Key { key: Key::Right }), Effect::None);
        }
        assert_eq!(
            sent_invocation(app.input(Input::Key { key: Key::Enter })),
            AbilityInvocation::cell_projectile(expected, delivery)
        );

        let (mut app, delivery) = elevated_launch(&[(2, 0, 1)], Some(5));
        let observation = &app.state.as_ref().unwrap().state().observation;
        let (x, y) = tor_client_ascii::render::cell_center(
            observation,
            Position {
                x: steps,
                y: 0,
                z: expected[2],
            },
        )
        .expect("drawn column");
        assert_eq!(
            preview_reply(app.input(Input::Click { x, y })).invocation,
            AbilityInvocation::cell_projectile(expected, delivery)
        );
    }
}
