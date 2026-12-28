use tor_client_3d_model::{
    aim_ray_cells, chebyshev_distance, classify_range, view, Ability, Carried, Cmd, Hotbar,
    HotbarEntry, ItemModel, PendingSwap, ProjectileMemory, RangeBand, ResolvedSlot, SwapStep, View,
};
use tor_client_common::{items::ItemOperation, test_support::observation, ClientState, Palette};
use tor_protocol::{
    AbilityTargetKind, CellView, ItemClass, ItemTarget, Position, ProjectileRangeView, Snapshot,
    StreamContext, StreamId,
};

fn item(n: u8, name: &str, class: ItemClass) -> Carried {
    Carried {
        surface: tor_client_3d_model::ItemSurface::Neutral,
        id: ItemTarget::from_digest([n; 32]),
        model: ItemModel::Placeholder,
        name: name.into(),
        class,
        quantity: 1,
        description: String::new(),
        equipped: None,
        can_equip: false,
        drinkable: false,
        portable_light: None,
        edible: false,
        readable: false,
        device: None,
        launch_range: None,
        throw_range: None,
    }
}

fn fixture() -> View {
    let observed = observation();
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
        "context":StreamContext{stream:StreamId("ui-overhaul".into()),epoch:0},
        "actor":observed.actor,"branch":"play","cursor":{"sequence":"0","tick":observed.tick.to_string()},
        "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
        "state":{"snapshot":"ui-overhaul-fixture","wizard_game":false,"revision":"0","observation":observed}
    }))
    .unwrap();
    view(
        &ClientState::from_snapshot(snapshot).unwrap(),
        &Palette::default(),
    )
}

fn skill(id: &str, name: &str, target: AbilityTargetKind) -> Ability {
    let mut a = tor_client_common::test_support::ability(id);
    a.name = name.into();
    a.target_kind = target;
    a.reach = if target == AbilityTargetKind::SelfOnly {
        tor_protocol::AbilityReach::SelfOnly
    } else {
        tor_protocol::AbilityReach::Projectile
    };
    Ability::project(&observation(), a)
}

#[test]
fn hotbar_auto_seeds_search_and_ranged_abilities_without_overwriting_user_slots() {
    let mut v = fixture();
    v.abilities = vec![
        skill(
            "rogue.throw",
            "Throw",
            AbilityTargetKind::DirectionalProjectile,
        ),
        skill("rogue.search", "Search", AbilityTargetKind::SelfOnly),
        skill(
            "rogue.launch",
            "Launch",
            AbilityTargetKind::DirectionalProjectile,
        ),
    ];
    let potion = item(7, "Healing potion", ItemClass::Potion);
    v.inventory = vec![potion.clone()];

    let mut bar = Hotbar::default();
    bar.reconcile(&v);
    // Search gets priority 0, Launch gets priority 1, Throw gets priority 2.
    assert_eq!(
        bar.slots[0],
        Some(HotbarEntry::Ability("rogue.search".into()))
    );
    assert_eq!(
        bar.slots[1],
        Some(HotbarEntry::Ability("rogue.launch".into()))
    );
    assert_eq!(
        bar.slots[2],
        Some(HotbarEntry::Ability("rogue.throw".into()))
    );
    // RMB auto-seeds to the first directional projectile ability.
    assert!(matches!(bar.rmb, Some(HotbarEntry::Ability(_))));

    // User clears slot 0 and puts a potion there; reconcile must not re-seed Search.
    bar.assign(0, HotbarEntry::Item(potion.id));
    bar.reconcile(&v);
    assert_eq!(bar.slots[0], Some(HotbarEntry::Item(potion.id)));
    assert!(matches!(
        bar.resolve(&v, bar.slots[0].as_ref()),
        ResolvedSlot::Item { item } if item.id == potion.id
    ));

    // When the potion is consumed/removed, slot stays pinned as DepletedItem instead of shifting.
    v.inventory.clear();
    assert!(matches!(
        bar.resolve(&v, bar.slots[0].as_ref()),
        ResolvedSlot::DepletedItem { id } if id == potion.id
    ));
    assert_eq!(
        bar.slots[1],
        Some(HotbarEntry::Ability("rogue.launch".into()))
    );
}

#[test]
fn aim_ray_classifies_short_long_out_of_range_and_solid_wall_obstruction() {
    let mut v = fixture();
    v.feet = Position { x: 0, y: 0, z: 0 };
    let range = Some(ProjectileRangeView {
        short_cells: 2,
        long_cells: 4,
    });
    // Place a solid wall at (3, 0, 0).
    let wall: CellView = serde_json::from_value(serde_json::json!({
        "key": "wall-3-0",
        "position": {"x": 3, "y": 0, "z": 0},
        "wall": true,
        "stairs_up": false,
        "stairs_down": false,
        "lit": true,
        "door": null,
        "trap": null,
        "style": null,
        "face_overrides": [],
        "object_presentation": null
    }))
    .unwrap();
    v.visible.push(wall);

    let ray = aim_ray_cells(&v, Position { x: 5, y: 0, z: 0 }, range);
    assert_eq!(ray.len(), 5);
    assert_eq!(ray[0].band, RangeBand::Short);
    assert_eq!(ray[1].band, RangeBand::Short);
    assert_eq!(ray[2].band, RangeBand::OutOfRange); // Wall at (3,0,0)
    assert!(ray[2].blocked);
    assert_eq!(ray[3].band, RangeBand::OutOfRange); // Behind wall
    assert!(ray[3].blocked);
    assert_eq!(chebyshev_distance(v.feet, Position { x: 4, y: 2, z: 0 }), 4);
    assert_eq!(classify_range(3, range, false), RangeBand::Long);
    assert_eq!(classify_range(5, range, false), RangeBand::OutOfRange);
}

#[test]
fn pending_swap_sequences_unequip_then_equip_and_aborts_on_refusal() {
    let mut v = fixture();
    v.has_control = true;
    v.can_act = true;
    let old_sword = Carried {
        equipped: Some("wielded".into()),
        ..item(1, "Rusty sword", ItemClass::Weapon)
    };
    let new_sword = Carried {
        can_equip: true,
        ..item(2, "Steel sword", ItemClass::Weapon)
    };
    v.inventory = vec![old_sword.clone(), new_sword.clone()];

    let (swap, first_cmd) = PendingSwap::start(&v, 10, old_sword.id, new_sword.id);
    assert!(matches!(
        first_cmd,
        Cmd::Use(id, ItemOperation::Unequip) if id == old_sword.id
    ));
    // Same view_serial waits.
    assert!(matches!(swap.poll(&v, 10), SwapStep::Waiting));

    // If next ready view still shows old_sword equipped, abort cleanly.
    assert!(matches!(swap.poll(&v, 11), SwapStep::Abort(_)));

    // Once old_sword is unequipped, emit Equip for new_sword.
    v.inventory[0].equipped = None;
    assert!(matches!(
        swap.poll(&v, 11),
        SwapStep::Send(Cmd::Use(id, ItemOperation::Equip)) if id == new_sword.id
    ));
}

#[test]
fn projectile_memory_and_equipped_ranged_launcher_detection() {
    let mut v = fixture();
    v.abilities = vec![skill(
        "rogue.launch",
        "Launch",
        AbilityTargetKind::DirectionalProjectile,
    )];
    let bow = Carried {
        equipped: Some("wielded".into()),
        launch_range: Some(ProjectileRangeView {
            short_cells: 6,
            long_cells: 12,
        }),
        ..item(10, "Shortbow", ItemClass::Weapon)
    };
    v.inventory = vec![bow.clone()];
    let (weapon, ability) = v.equipped_ranged_launcher().expect("equipped bow detected");
    assert_eq!(weapon.id, bow.id);
    assert_eq!(ability.id, "rogue.launch");

    let mut mem = ProjectileMemory::default();
    let arrows = ItemTarget::from_digest([11; 32]);
    mem.remember_source("rogue.launch", bow.id);
    mem.remember_ammo("rogue.launch", arrows);
    let loadout = mem.get("rogue.launch");
    assert_eq!(loadout.source, Some(bow.id));
    assert_eq!(loadout.ammo, Some(arrows));
}
