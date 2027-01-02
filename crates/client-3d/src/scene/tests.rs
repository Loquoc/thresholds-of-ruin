use super::*;
use tor_client_3d_model::Actor;

#[derive(Resource)]
struct Fixture(View);

#[test]
fn spectator_narration_waits_for_geometry_and_preserves_identical_actions() {
    let mut game = Game::default();
    let mut view = crate::test_support::view(1);
    view.picture_current = false;
    for _ in 0..2 {
        view.narration.push("You move east.".into());
        present_narration(&mut game, &mut view);
        assert!(game.log.is_empty());
    }
    view.picture_current = true;
    present_narration(&mut game, &mut view);
    present_narration(&mut game, &mut view);
    assert_eq!(
        game.log.iter().map(String::as_str).collect::<Vec<_>>(),
        ["You move east."; 2]
    );
}

#[test]
fn resisted_gaze_and_fear_keep_cues_without_scheduling_a_dodge() {
    use tor_protocol::AbilityOutcome::{Applied, Miss};

    for (model, ability, outcome, motion, dodge, bolts, halos) in [
        (
            CreatureModel::Medusa,
            "rogue.confusing_gaze",
            Miss,
            Move::Gaze,
            false,
            1,
            1,
        ),
        (
            CreatureModel::Medusa,
            "rogue.confusing_gaze",
            Applied,
            Move::Gaze,
            false,
            1,
            1,
        ),
        (
            CreatureModel::Griffin,
            "rogue.fear",
            Miss,
            Move::Fear,
            false,
            0,
            3,
        ),
        (
            CreatureModel::Human,
            "basic_melee",
            Miss,
            Move::Strike,
            true,
            0,
            0,
        ),
    ] {
        let mut app = app(model);
        app.add_systems(Update, react.after(creatures::loading::poll));
        let target = ActorTarget::from_digest([7; 32]);
        let caster = {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            let actor = &fixture.0.actors[0];
            let mut defender = actor.clone();
            let caster = actor.id;
            defender.id = target;
            defender.model = CreatureModel::Human;
            defender.position.x += 1;
            fixture.0.actors.push(defender);
            caster
        };
        update(&mut app);
        app.world_mut()
            .resource_mut::<Fixture>()
            .0
            .events
            .push(Happening::Ability {
                caster: Some(caster),
                target: Some(target),
                id: ability.into(),
                name: String::new(),
                outcome,
                strike: None,
            });
        app.update();

        let world = app.world_mut();
        let actors = &world.resource::<Game>().actors;
        let caster = actors[&caster];
        let defender = actors[&target];
        let anim = world.get::<Anim>(caster).unwrap();
        assert_eq!(anim.action.map(|(action, _)| action), Some(motion));
        assert_eq!(
            world.get::<Anim>(defender).unwrap().dodge_pending(),
            dodge,
            "{ability} {outcome:?}: incorrect physical dodge"
        );
        assert_eq!(world.query::<&creatures::Bolt>().iter(world).count(), bolts);
        assert_eq!(world.query::<&creatures::Fade>().iter(world).count(), halos);
    }
}

#[test]
fn pending_figures_accept_disclosed_movement_changes_and_disappearance() {
    let mut app = app(CreatureModel::Human);
    app.world_mut()
        .insert_resource(creatures::loading::ModelLoading::blocked_for_tests());
    app.update();
    let id = app.world().resource::<Fixture>().0.actors[0].id;
    let first = app.world().resource::<Game>().actors[&id];
    assert_eq!(
        app.world().get::<creatures::Rig>(first).unwrap().plan,
        creatures::Plan::Marker
    );
    assert!(
        app.world().get::<crate::picking::Pick>(first).is_some(),
        "an egg is still selectable"
    );
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.actors[0].position.x = 2;
        fixture.0.actors[0].name = "updated while loading".into();
        fixture.0.actors[0].hostile = true;
    }
    app.update();
    assert_eq!(app.world().resource::<Game>().actors[&id], first);
    let body = app.world().get::<ActorBody>(first).unwrap();
    assert_eq!(body.goal.x, 2.0);
    assert_eq!(body.name, "updated while loading");
    assert!(body.hostile);
    app.world_mut().resource_mut::<Fixture>().0.actors[0].model = CreatureModel::Emu;
    app.update();
    let replacement = app.world().resource::<Game>().actors[&id];
    assert_ne!(replacement, first);
    assert!(!app.world().entities().contains(first));
    assert!(app
        .world()
        .get::<creatures::loading::PendingModel>(replacement)
        .is_some());
    app.world_mut().resource_mut::<Fixture>().0.actors.clear();
    app.update();
    assert!(app.world().resource::<Game>().actors.is_empty());
    assert!(!app.world().entities().contains(replacement));
}

#[test]
fn identifying_a_corpse_refreshes_its_cached_recipe_without_rebuilding_unchanged_views() {
    use tor_protocol::{AppearanceSeed, ItemTarget};
    let mut app = app(CreatureModel::Placeholder);
    let id = ItemTarget::from_digest([81; 32]);
    app.world_mut()
        .resource_mut::<Fixture>()
        .0
        .items
        .push(tor_client_3d_model::GroundItem {
            surface: tor_client_3d_model::ItemSurface::Neutral,
            corpse_seed: None,
            corpse_gender: None,
            model: ItemModel::Corpse,
            corpse_model: CreatureModel::Placeholder,
            id,
            name: "unknown remains".into(),
            class: ItemClass::Corpse,
            quantity: 1,
            description: String::new(),
            position: Position { x: 1, y: 0, z: 0 },
            reachable: false,
        });
    update(&mut app);
    let before = app.world().resource::<Game>().corpses[&id].entity;
    update(&mut app);
    assert_eq!(
        app.world().resource::<Game>().corpses[&id].entity,
        before,
        "unchanged view retains its rig"
    );
    {
        let mut view = app.world_mut().resource_mut::<Fixture>();
        view.0.items[0].corpse_seed = Some(AppearanceSeed::from_digest([19; 32]));
        view.0.items[0].corpse_model = CreatureModel::Zombie;
        view.0.items[0].name = "zombie remains".into();
        view.0.revision += 1;
        view.0.shown.revision = view.0.revision;
    }
    update(&mut app);
    let after = app.world().resource::<Game>().corpses[&id].entity;
    assert_ne!(
        before, after,
        "newly disclosed source must replace the generic corpse"
    );
    assert!(
        !app.world().entities().contains(before),
        "the old marker is removed"
    );
    assert!(
        app.world()
            .get::<creatures::Rig>(after)
            .unwrap()
            .joint(J::Head)
            .is_some(),
        "disclosed zombie uses its articulated recipe"
    );
    update(&mut app);
    assert_eq!(app.world().resource::<Game>().corpses[&id].entity, after);
}

fn connected_scene(net: Net) -> App {
    let mut app = app(CreatureModel::Placeholder);
    app.insert_resource(net)
        .init_resource::<Time>()
        .init_resource::<crate::settings::Settings>()
        .init_resource::<ButtonInput<KeyCode>>();
    app
}

fn delayed_charge(feedback: impl IntoIterator<Item = NetEvent>) -> App {
    use bevy::ecs::system::RunSystemOnce;
    use tor_client_common::compositor::Silence;

    let (net, mut sent, events) = crate::net::test_session();
    let mut app = connected_scene(net);
    // The approach has ended next to the same durable enemy.
    let target = {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.has_control = true;
        fixture.0.can_act = true;
        fixture.0.actors[0].hostile = true;
        fixture.0.actors[0].id
    };
    update(&mut app);
    let world = app.world_mut();
    world.resource_mut::<interact::Pursuit>().chase(target);
    world.run_system_once(interact::pursue).unwrap();
    assert!(matches!(sent.try_recv().unwrap().command, Cmd::Attack(id) if id == target));

    events.send(NetEvent::Delayed(Silence::Unanswered)).unwrap();
    world.run_system_once(receive).unwrap();
    world.run_system_once(interact::pursue).unwrap();
    assert!(world.resource::<Game>().busy);
    assert!(!world.resource::<Game>().status.is_empty());
    assert!(sent.try_recv().is_err());

    for event in feedback {
        events.send(event).unwrap();
        world.run_system_once(receive).unwrap();
        world.run_system_once(interact::pursue).unwrap();
        assert!(world.resource::<Game>().busy);
        assert!(sent.try_recv().is_err());
    }

    let mut after = world.resource::<Fixture>().0.clone();
    after.revision += 1;
    after.shown.revision = after.revision;
    after.picture_sequence += 1;
    after.shown.cursor.sequence = after.picture_sequence;
    events.send(NetEvent::View(Box::new(after))).unwrap();
    events.send(NetEvent::Ready).unwrap();
    // The scene consumes the view and its trailing Ready on distinct frames.
    for _ in 0..2 {
        world.run_system_once(receive).unwrap();
        world.run_system_once(interact::pursue).unwrap();
    }
    assert!(
        sent.try_recv().is_err(),
        "one click must spend only one attack"
    );
    assert!(!world.resource::<interact::Pursuit>().active());
    assert!(!world.resource::<Game>().busy);
    app
}

#[test]
fn a_delayed_charge_that_lands_does_not_attack_the_surviving_target_again() {
    let app = delayed_charge([]);
    assert!(app.world().resource::<Game>().status.is_empty());
}

#[test]
fn storage_warning_during_a_delayed_charge_does_not_repeat_the_blow() {
    let warning = "Saving is behind schedule.";
    let app = delayed_charge([
        NetEvent::StorageWarning(warning.into()),
        NetEvent::PictureDelayed,
    ]);
    let game = app.world().resource::<Game>();
    assert!(
        game.status == warning || (game.log_received > 0 && game.log.iter().any(|s| s == warning)),
        "the player must still see the warning after the picture arrives"
    );
}

#[test]
fn storage_refusal_ends_a_delayed_charge_even_when_the_target_is_still_in_reach() {
    let refusal = "Still saving. That action didn't start.";
    let app = delayed_charge([
        NetEvent::SaveRefused(refusal.into()),
        NetEvent::PictureDelayed,
    ]);
    assert_eq!(app.world().resource::<Game>().status, refusal);
}

#[test]
fn storage_warning_after_a_refusal_keeps_the_reason_visible() {
    let refusal = "Still saving. That action didn't start.";
    let app = delayed_charge([
        NetEvent::SaveRefused(refusal.into()),
        NetEvent::PictureDelayed,
        NetEvent::StorageWarning("Saving is behind schedule.".into()),
    ]);
    assert_eq!(app.world().resource::<Game>().status, refusal);
}

#[test]
fn a_save_warning_does_not_unlock_the_scene_before_the_refusal_and_readiness() {
    use bevy::ecs::system::RunSystemOnce;
    let (net, _sent, events) = crate::net::test_session();
    let mut app = connected_scene(net);
    let world = app.world_mut();
    world.resource_mut::<Game>().busy = true;
    events
        .send(NetEvent::StorageWarning("late".into()))
        .unwrap();
    world.run_system_once(receive).unwrap();
    assert!(world.resource::<Game>().busy);
    assert_eq!(world.resource::<Game>().status, "late");
    events
        .send(NetEvent::SaveRefused("declined".into()))
        .unwrap();
    events.send(NetEvent::Ready).unwrap();
    world.run_system_once(receive).unwrap();
    assert!(!world.resource::<Game>().busy);
    assert_eq!(world.resource::<Game>().status, "declined");
}

#[test]
fn a_save_refusal_drops_the_action_waiting_behind_it() {
    use bevy::ecs::system::RunSystemOnce;
    let (net, mut sent, events) = crate::net::test_session();
    let mut app = connected_scene(net);
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.has_control = true;
        fixture.0.can_act = true;
    }
    update(&mut app);
    let world = app.world_mut();
    let ask = |world: &mut World| {
        world.resource_scope(|world, mut game: Mut<Game>| {
            game.send(world.resource::<Net>(), Cmd::Wait)
        })
    };
    assert!(ask(world));
    assert!(matches!(sent.try_recv().unwrap().command, Cmd::Wait));
    assert!(!ask(world));
    assert!(world.resource::<Game>().queued.is_some());

    let refusal = "Still saving. That action didn't start.";
    events.send(NetEvent::SaveRefused(refusal.into())).unwrap();
    events.send(NetEvent::Ready).unwrap();
    world.run_system_once(receive).unwrap();
    world.run_system_once(crate::queued_input::flush).unwrap();
    assert!(sent.try_recv().is_err(), "only a new tap may try again");
    assert!(!world.resource::<Game>().busy);
    assert_eq!(world.resource::<Game>().status, refusal);
    assert!(ask(world), "a new tap is sent at once");
}

#[test]
fn delays_before_or_after_a_real_failure_keep_its_reason_visible() {
    use bevy::ecs::system::RunSystemOnce;
    use tor_client_common::compositor::Silence;

    let (net, _sent, events) = crate::net::test_session();
    let mut app = connected_scene(net);
    let world = app.world_mut();
    world.resource_mut::<Game>().busy = true;
    let refusal = "The target moved out of reach.";
    events.send(NetEvent::Delayed(Silence::Unanswered)).unwrap();
    events.send(NetEvent::Status(refusal.into())).unwrap();
    events
        .send(NetEvent::Delayed(Silence::FailedWithoutPermissions))
        .unwrap();
    events.send(NetEvent::PictureDelayed).unwrap();
    events.send(NetEvent::Ready).unwrap();
    world.run_system_once(receive).unwrap();
    assert!(!world.resource::<Game>().busy);
    assert_eq!(world.resource::<Game>().status, refusal);
}

#[test]
fn a_new_stream_or_branch_drops_abandoned_ui_intentions_and_state_cues() {
    let mut app = app(CreatureModel::Placeholder);
    update(&mut app);
    app.world_mut()
        .resource_mut::<interact::Pursuit>()
        .fetch(tor_protocol::ItemTarget::from_digest([9; 32]));
    app.world_mut().resource_mut::<interact::Panel>().open = true;
    {
        let mut game = app.world_mut().resource_mut::<Game>();
        game.hurt = 0.3;
        game.log.push_back("abandoned future".into());
    }
    {
        let mut view = app.world_mut().resource_mut::<Fixture>();
        view.0.context.epoch += 1;
        view.0.shown.input.stream = view.0.context.clone();
        view.0.branch.0 = "rewound".into();
        view.0.shown.branch = view.0.branch.clone();
    }
    update(&mut app);
    let mut retained = Vec::new();
    if app.world().resource::<interact::Pursuit>().active() {
        retained.push("pursuit");
    }
    if app.world().resource::<interact::Panel>().open {
        retained.push("inventory selection");
    }
    let game = app.world().resource::<Game>();
    if game.hurt > 0.0 {
        retained.push("wound cue");
    }
    if !game.log.is_empty() {
        retained.push("abandoned narration");
    }
    assert!(
        retained.is_empty(),
        "old scope state survived: {retained:?}"
    );
}

#[allow(clippy::too_many_arguments)] // A Bevy test system takes its queries as parameters.
fn project(
    mut commands: Commands,
    mut game: ResMut<Game>,
    palette: Res<Palette>,
    mut library: ResMut<PropLibrary>,
    mut meshes: ResMut<Assets<Mesh>>,
    view: Res<Fixture>,
    mut bodies: Query<&mut ActorBody>,
    mut actor_states: Query<
        (
            &mut Transform,
            &mut Anim,
            &mut creatures::Rig,
            Has<creatures::loading::PendingModel>,
        ),
        With<ActorBody>,
    >,
) {
    align(&mut commands, &mut game, &view.0);
    build_actors(
        &mut commands,
        &mut game,
        &palette,
        &mut library,
        &mut meshes,
        None,
        &view.0,
        &mut bodies,
        &mut actor_states,
    );
    let offset = game.offset;
    game.pending.extend(plan_events(&view.0, offset));
    build_items(&mut commands, &mut game, &mut library, &mut meshes, &view.0);
    game.view = Some(view.0.clone());
}

#[test]
fn only_the_same_cosmetic_identity_in_the_same_3d_cell_reuses_a_fallen_body() {
    use tor_protocol::{AppearanceGender, AppearanceSeed, ItemTarget};
    let male = Some(AppearanceGender::Male);
    for (height, seed, model, gender, expected) in [
        (3, 19, CreatureModel::Placeholder, male, false),
        (0, 37, CreatureModel::Placeholder, male, false),
        (0, 19, CreatureModel::Equine, male, false),
        (
            0,
            19,
            CreatureModel::Placeholder,
            Some(AppearanceGender::Female),
            false,
        ),
        (0, 19, CreatureModel::Placeholder, male, true),
    ] {
        let mut app = app(CreatureModel::Placeholder);
        update(&mut app);
        let entity = *app
            .world()
            .resource::<Game>()
            .actors
            .values()
            .next()
            .unwrap();
        app.world_mut().resource_mut::<Game>().dying.push(DeadBody {
            id: ActorTarget::from_digest([4; 32]),
            entity,
            cell: IVec3::new(1, 0, 0),
            appearance: creatures::BodyAppearance::new(
                CreatureModel::Placeholder,
                Some(AppearanceSeed::from_digest([19; 32])),
                male,
            ),
            age: 0.0,
            holds: false,
            claimed: false,
        });
        app.world_mut()
            .resource_mut::<Fixture>()
            .0
            .items
            .push(tor_client_3d_model::GroundItem {
                surface: tor_client_3d_model::ItemSurface::Neutral,
                model: ItemModel::Corpse,
                corpse_model: model,
                corpse_seed: Some(AppearanceSeed::from_digest([seed; 32])),
                corpse_gender: gender,
                id: ItemTarget::from_digest([8; 32]),
                name: "first name corpse".into(),
                class: ItemClass::Corpse,
                quantity: 1,
                description: String::new(),
                position: Position {
                    x: 1,
                    y: 0,
                    z: height,
                },
                reachable: false,
            });
        update(&mut app);
        assert_eq!(
            app.world().resource::<Game>().dying[0].holds,
            expected,
            "height={height}, seed={seed}, model={model:?}, gender={gender:?}"
        );
    }
}

fn app(model: CreatureModel) -> App {
    let actor = Actor {
        airborne: false,
        appearance_seed: None,
        gender: None,
        id: ActorTarget::from_digest([4; 32]),
        model,
        wearing: Default::default(),
        attire: Default::default(),
        name: "first name".into(),
        description: String::new(),
        position: Position { x: 1, y: 0, z: 0 },
        hostile: false,
        injury: None,
        is_self: false,
    };
    let cell = CellView {
        object_presentation: None,
        lit: true,
        key: "occupied".into(),
        position: actor.position,
        wall: false,
        material: String::new(),
        trap: None,
        door: None,
        asset: None,
        stairs_up: false,
        stairs_down: false,
        place_hint: false,
        visible_faces: 0,
        face_overrides: Vec::new(),
        style: None,
    };
    let mut view = crate::test_support::view(0);
    view.visible = vec![cell];
    view.actors = vec![actor];
    let mut materials = Assets::<StandardMaterial>::default();
    let library = PropLibrary::new(PropMaterials::new(&mut materials));
    let mut app = App::new();
    app.init_resource::<Game>()
        .init_resource::<interact::Pursuit>()
        .init_resource::<interact::Panel>()
        .init_resource::<interact::Hover>()
        .insert_resource(Fixture(view))
        .insert_resource(library)
        .insert_resource(materials)
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<CaveMaterial>>()
        .insert_resource(Palette {
            ring: default(),
            cave_mat: default(),
            surface_mats: default(),
            mixed_mats: default(),
            crystal_mat: default(),
            hostile_ring: default(),
            atlas: None,
        })
        .add_systems(Update, (project, creatures::loading::poll).chain());
    app
}

#[test]
fn observer_role_and_interaction_target_do_not_change_the_rendered_appearance() {
    let rendered = |own, target, variation| {
        let mut app = app(CreatureModel::Equine);
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            let actor = &mut fixture.0.actors[0];
            actor.id = ActorTarget::from_digest([target; 32]);
            actor.is_self = own;
            actor.appearance_seed =
                Some(tor_protocol::AppearanceSeed::from_digest([variation; 32]));
        }
        update(&mut app);
        let entity = *app
            .world()
            .resource::<Game>()
            .actors
            .values()
            .next()
            .unwrap();
        app.world()
            .get::<ActorBody>(entity)
            .unwrap()
            .appearance_key
            .clone()
    };
    let own = rendered(true, 1, 19);
    assert_eq!(own, rendered(false, 2, 19));
    assert_ne!(
        own,
        rendered(false, 2, 37),
        "positive control: distinct individuals have procedural variation"
    );
}

#[test]
fn repeated_body_cells_create_one_rig_and_one_label() {
    let mut app = app(CreatureModel::Placeholder);
    let mut upper = app.world().resource::<Fixture>().0.actors[0].clone();
    upper.position.z += 1;
    app.world_mut()
        .resource_mut::<Fixture>()
        .0
        .actors
        .push(upper);
    update(&mut app);
    let game = app.world().resource::<Game>();
    assert_eq!(game.actors.len(), 1);
    assert_eq!(
        game.labels.len(),
        1,
        "deferred body creation must not leak a second label"
    );
}

#[test]
fn late_hands_use_the_latest_primary_even_when_empty_without_another_view() {
    let mut app = app(CreatureModel::Human);
    let world = app.world_mut();
    let second = ActorTarget::from_digest([8; 32]);
    let first = {
        let mut fixture = world.resource_mut::<Fixture>();
        let primary = fixture.0.actors[0].clone();
        let mut other = primary.clone();
        other.id = second;
        other.position.x += 2;
        other.wearing.weapons = [Some(ItemModel::Wand), Some(ItemModel::Mace)];
        fixture.0.actors.push(other);
        primary.id
    };
    world.run_system_cached(project).unwrap();
    let root = world.resource::<Game>().actors[&first];
    assert!(world
        .get::<creatures::loading::PendingModel>(root)
        .is_some());
    {
        let mut fixture = world.resource_mut::<Fixture>();
        fixture.0.actors[1].wearing.weapon_surfaces[0] = ItemSurface::Wand(2);
        let mut alias = fixture.0.actors[0].clone();
        alias.position.z += 1;
        alias.wearing.weapons[0] = Some(ItemModel::Mace);
        fixture.0.actors.push(alias);
    }
    world.run_system_cached(project).unwrap();
    // Only the loader may run now. Replaying project every frame would
    // conceal a missed attachment when the server sends no further view.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while world
        .query::<&creatures::loading::PendingModel>()
        .iter(world)
        .next()
        .is_some()
    {
        creatures::loading::poll(world);
        assert!(
            std::time::Instant::now() < deadline,
            "model preparation timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    for replay in [false, true] {
        if replay {
            world.run_system_cached(project).unwrap();
        }
        let game = world.resource::<Game>();
        assert!(
            !game.held.contains_key(&game.hands[&root].right().unwrap()),
            "alias overrode empty primary"
        );
        let other = game.hands[&game.actors[&second]].right().unwrap();
        let (appearance, child) = game.held[&other];
        assert_eq!(appearance, (ItemModel::Wand, ItemSurface::Wand(2)));
        assert_eq!(world.get::<ChildOf>(child).unwrap().parent(), other);
        let left = game.hands[&game.actors[&second]].0[1].unwrap();
        let (appearance, child) = game.held[&left];
        assert_eq!(appearance, (ItemModel::Mace, ItemSurface::Neutral));
        assert_eq!(world.get::<ChildOf>(child).unwrap().parent(), left);
    }
}

#[test]
fn every_disclosed_cell_contributes_to_a_cached_figures_lighting() {
    use lighting::Appearance;
    let mut app = app(CreatureModel::Placeholder);
    let world = app.world_mut();
    let id = {
        let mut fixture = world.resource_mut::<Fixture>();
        let mut upper = fixture.0.actors[0].clone();
        upper.position.z += 1;
        let id = upper.id;
        fixture.0.actors.push(upper);
        id
    };
    world.run_system_cached(project).unwrap();
    let root = world.resource::<Game>().actors[&id];
    assert_eq!(world.get::<Appearance>(root), Some(&Appearance::Unlit));
    {
        let mut fixture = world.resource_mut::<Fixture>();
        let mut cell = fixture.0.visible[0].clone();
        cell.position.z += 1;
        cell.key = "upper".into();
        fixture.0.visible.push(cell);
    }
    for (lower, upper, expected) in [
        (true, true, Appearance::Lit),
        (false, true, Appearance::Unlit),
        (true, false, Appearance::Unlit),
    ] {
        let mut fixture = world.resource_mut::<Fixture>();
        fixture.0.visible[0].lit = lower;
        fixture.0.visible[1].lit = upper;
        world.run_system_cached(project).unwrap();
        assert_eq!(world.get::<Appearance>(root), Some(&expected));
    }
}

#[test]
fn a_cached_rig_does_not_jump_to_a_later_alias_in_the_same_view() {
    let mut app = app(CreatureModel::Placeholder);
    update(&mut app);
    let entity = *app
        .world()
        .resource::<Game>()
        .actors
        .values()
        .next()
        .unwrap();
    let expected = app.world().get::<ActorBody>(entity).unwrap().goal;
    let mut echo = app.world().resource::<Fixture>().0.actors[0].clone();
    echo.position.x += 5;
    app.world_mut()
        .resource_mut::<Fixture>()
        .0
        .actors
        .push(echo);
    update(&mut app);
    assert_eq!(
        app.world().get::<ActorBody>(entity).unwrap().goal,
        expected,
        "a repeated target must not overwrite its primary rig later in the same reconciliation"
    );
}

#[test]
fn disclosed_renaming_updates_the_existing_label() {
    let mut app = app(CreatureModel::Placeholder);
    update(&mut app);
    app.world_mut().resource_mut::<Fixture>().0.actors[0].name = "new name".into();
    update(&mut app);
    let actor = *app
        .world()
        .resource::<Game>()
        .actors
        .values()
        .next()
        .unwrap();
    let body = app.world().get::<ActorBody>(actor).unwrap();
    assert_eq!(body.name, "new name");
    assert_eq!(app.world().get::<Text>(body.label).unwrap().0, "new name");
}

#[test]
fn hostility_changes_refresh_the_label_cue_as_well_as_the_ring() {
    let mut app = app(CreatureModel::Placeholder);
    update(&mut app);
    app.world_mut().resource_mut::<Fixture>().0.actors[0].hostile = true;
    update(&mut app);
    let actor = *app
        .world()
        .resource::<Game>()
        .actors
        .values()
        .next()
        .unwrap();
    let body = app.world().get::<ActorBody>(actor).unwrap();
    assert_eq!(
        app.world().get::<TextColor>(body.label).unwrap().0,
        Color::srgb(1.0, 0.55, 0.5)
    );
}

#[test]
fn a_removed_body_does_not_leave_a_stale_hand_entry() {
    let mut app = app(CreatureModel::Humanoid);
    update(&mut app);
    assert_eq!(app.world().resource::<Game>().hands.len(), 1);
    app.world_mut().resource_mut::<Fixture>().0.actors.clear();
    update(&mut app);
    assert!(
        app.world().resource::<Game>().hands.is_empty(),
        "removed rigs cannot retain hand references"
    );
}

#[test]
fn a_body_is_not_lowered_into_unseen_space_beneath_its_disclosed_cell() {
    let mut app = app(CreatureModel::Placeholder);
    let position = Position { x: 1, y: 0, z: 5 };
    {
        let mut view = app.world_mut().resource_mut::<Fixture>();
        view.0.actors[0].position = position;
        view.0.visible[0].position = position;
    }
    update(&mut app);
    let actor = *app
        .world()
        .resource::<Game>()
        .actors
        .values()
        .next()
        .unwrap();
    assert_eq!(
        app.world().get::<ActorBody>(actor).unwrap().goal,
        stand(ivec(position))
    );
}

fn project_terrain(
    mut commands: Commands,
    mut game: ResMut<Game>,
    mut palette: ResMut<Palette>,
    mut library: ResMut<PropLibrary>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut cave_materials: ResMut<Assets<CaveMaterial>>,
    view: Res<Fixture>,
) {
    build_cells(
        &mut commands,
        &mut game,
        &mut palette,
        &mut library,
        &mut meshes,
        &mut cave_materials,
        &view.0,
    );
    // Settle the rock at once; spreading it over frames has its own test.
    publish_chunks(
        &mut commands,
        &mut game,
        &mut palette,
        &mut meshes,
        &mut cave_materials,
        usize::MAX,
    );
}

#[test]
fn a_newly_seen_room_is_meshed_over_several_frames_nearest_first() {
    let mut app = app(CreatureModel::Placeholder);
    app.add_systems(Update, project_terrain.after(project));
    update(&mut app);
    let chunk = |n: i32| IVec3::new(n * crate::cave::CHUNK, 0, 0);
    let mut game = app.world_mut().resource_mut::<Game>();
    for n in 0..40 {
        game.cave.solids.insert(
            chunk(n),
            Solid {
                seen: true,
                lit: true,
                key: n as u64,
            },
        );
        game.pending_chunks.insert(IVec3::new(n, 0, 0));
    }
    let mut stream = Schedule::default();
    stream.add_systems(stream_chunks);
    let mut waiting = 40;
    let mut frames = 0;
    while waiting > 0 {
        stream.run(app.world_mut());
        let game = app.world().resource::<Game>();
        let left = game.pending_chunks.len();
        assert!((1..=8).contains(&(waiting - left)), "one bounded batch");
        // Everything still waiting lies beyond everything already meshed.
        assert!(game
            .pending_chunks
            .iter()
            .all(|chunk| chunk.x >= 40 - left as i32));
        waiting = left;
        frames += 1;
    }
    assert!(frames >= 5);
    stream.run(app.world_mut());
    assert!(app.world().resource::<Game>().pending_chunks.is_empty());
}

#[test]
fn concept_kit_marks_are_attached_keyed_and_face_scoped() {
    use bevy::mesh::VertexAttributeValues;
    use tor_protocol::{AtmosphereView, FaceOverrideView};

    let mut app = app(CreatureModel::Placeholder);
    app.add_systems(Update, project_terrain.after(project));
    let mut render = |surface: &str, mark: &str, key: &str, visible_faces: u8| {
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            fixture.0.actors.clear();
            fixture.0.cell_styles = vec![AtmosphereView {
                form: Some(
                    if surface == "stone.ashlar" {
                        "shell.coursed"
                    } else {
                        "shell.sculpted"
                    }
                    .into(),
                ),
                surface: Some(surface.into()),
                ..Default::default()
            }];
            let cell = &mut fixture.0.visible[0];
            cell.style = Some(0);
            cell.wall = true;
            cell.key = key.into();
            cell.visible_faces = visible_faces;
            cell.face_overrides = vec![FaceOverrideView {
                face: 1,
                marks: if mark.is_empty() {
                    vec![]
                } else {
                    vec![mark.into()]
                },
                ..Default::default()
            }];
        }
        app.update();
        let mut game = app.world_mut().resource_mut::<Game>();
        let chunk = game.cave.build(IVec3::ZERO);
        assert!(chunk.lights.is_empty() && chunk.crystals.iter().all(Option::is_none));
        assert!(game.items.is_empty());
        let mesh = &chunk.styled_rock[0].1;
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing points")
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("missing colors")
        };
        (points.clone(), colors.clone())
    };
    for (surface, mark) in [
        ("stone.limestone", "relief.flowstone"),
        ("stone.limestone", "mark.band"),
        ("stone.limestone", "formation.stalagmite"),
        ("stone.limestone", "formation.stalactite"),
        ("stone.ashlar", "relief.spiral"),
        ("stone.ashlar", "relief.panel"),
        ("stone.ashlar", "relief.incised"),
        ("stone.ashlar", "relief.coffer"),
        ("stone.basalt", "relief.columns"),
        ("stone.basalt", "formation.lava_drip"),
        ("stone.basalt", "relief.ropy"),
        ("stone.basalt", "mark.stain"),
        ("stone.basalt", "cover.ash"),
    ] {
        let plain = render(surface, "", "one", 2);
        let marked = render(surface, mark, "one", 2);
        assert!(marked != plain, "{mark} had no visible effect");
        if matches!(mark, "cover.ash" | "mark.stain") {
            assert_eq!(
                marked.0, plain.0,
                "flat pigment changed the mesh for {mark}"
            );
        }
        assert!(
            render(surface, mark, "one", 1) == plain,
            "{mark} leaked onto the opposite face"
        );
        assert!(
            render(surface, mark, "two", 2) != marked,
            "{mark} ignored its cell identity"
        );
        assert!(
            render(surface, mark, "one", 2) == marked,
            "{mark} changed on revisit"
        );
    }
}

#[test]
fn overhead_kit_uses_only_a_disclosed_wall_edge_and_keeps_the_room_open() {
    use bevy::mesh::VertexAttributeValues;
    use tor_protocol::{AtmosphereView, FaceOverrideView};
    let mut app = app(CreatureModel::Placeholder);
    app.add_systems(Update, project_terrain.after(project));
    let mut render = |face_mask: u8, support: bool, marked: bool| {
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            let mut cell = fixture.0.visible[0].clone();
            fixture.0.actors.clear();
            fixture.0.cell_styles = vec![AtmosphereView {
                surface: Some("stone.ashlar".into()),
                form: Some("shell.coursed".into()),
                ..Default::default()
            }];
            cell.wall = true;
            cell.style = Some(0);
            cell.face_overrides.clear();
            cell.position = Position { x: 1, y: 2, z: 3 };
            cell.visible_faces = face_mask;
            cell.key = "observed-ceiling".into();
            if marked {
                cell.face_overrides.push(FaceOverrideView {
                    face: 4,
                    marks: vec!["relief.coffer".into()],
                    ..Default::default()
                });
            }
            fixture.0.visible = vec![cell.clone()];
            if support {
                for z in 0..=2 {
                    cell.key = format!("wall-{z}");
                    cell.position = Position { x: 1, y: 3, z };
                    cell.visible_faces = 1 << 2;
                    cell.face_overrides.clear();
                    fixture.0.visible.push(cell.clone());
                }
            }
        }
        app.update();
        let mut game = app.world_mut().resource_mut::<Game>();
        let offset = bevy_cell(game.offset).as_vec3();
        let chunk = crate::cave::chunk_of(bevy_cell(game.offset + IVec3::new(1, 2, 3)));
        let built = game.cave.build(chunk);
        built
            .styled_rock
            .iter()
            .flat_map(|(_, mesh)| {
                let Some(VertexAttributeValues::Float32x3(v)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("missing vertices")
                };
                v.iter().map(|v| Vec3::from_array(*v) - offset)
            })
            .filter(|p| p.y > 2.35 && p.z < 2.48)
            .collect::<Vec<_>>()
    };
    let lip = render(1 << 4, true, true);
    assert!(
        !lip.is_empty(),
        "visible ceiling coffer next to its actual supporting wall disappeared"
    );
    assert!(
        lip.iter().all(|p| p.z > 2.10),
        "the ceiling covered the open center of the cell"
    );
    for (mask, support, marked) in [
        (1 << 5, true, true),
        (1 << 4, false, true),
        (1 << 4, true, false),
    ] {
        assert!(
            render(mask, support, marked).is_empty(),
            "fabricated an overhead detail"
        );
    }
}

#[test]
fn adjoining_cut_walls_fill_the_entire_perimeter_across_a_negative_chunk_seam() {
    use bevy::mesh::VertexAttributeValues;
    use tor_protocol::AtmosphereView;

    let mut app = app(CreatureModel::Placeholder);
    app.add_systems(Update, project_terrain.after(project));
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        let view = &mut fixture.0;
        view.actors.clear();
        view.cell_styles = ["shell.sculpted", "shell.packed", "shell.coursed"]
            .map(|form| AtmosphereView {
                form: Some(form.into()),
                surface: Some("stone.limestone".into()),
                ..Default::default()
            })
            .into();
        let template = view.visible[0].clone();
        view.visible = (-10..=-7)
            .zip([0, 0, 1, 2])
            .map(|(x, style)| {
                let mut wall = template.clone();
                wall.wall = true;
                wall.position.x = x;
                wall.position.y = -3;
                wall.position.z = 0;
                wall.key = format!("perimeter-{x}");
                wall.style = Some(style);
                wall
            })
            .collect();
    }
    app.update();
    let mut game = app.world_mut().resource_mut::<Game>();
    let offset = bevy_cell(game.offset);
    let mut cap = Vec::new();
    for x in [-9, -8] {
        let chunk = game
            .cave
            .build(crate::cave::chunk_of(offset + IVec3::new(x, 0, -3)));
        for mesh in chunk
            .rock
            .into_iter()
            .chain(chunk.styled_rock.into_iter().map(|(_, m)| m))
        {
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("missing wall geometry");
            };
            for tri in positions.as_chunks::<3>().0 {
                let p = tri.map(|v| Vec3::from_array(v) - offset.as_vec3());
                if p.iter().all(|v| (v.y + 0.15).abs() < 1e-5) {
                    cap.push(p.map(|v| Vec2::new(v.x, v.z)));
                }
            }
        }
    }
    // The old cut left front and back skins with background visible between
    // them. Check the whole width and depth of the strip, including joins.
    for i in 0..151 {
        for j in 0..27 {
            let q = Vec2::new(-10.29 + i as f32 * 0.024, -3.32 + j as f32 * 0.0245);
            assert!(cap.iter().any(|p| (0..3).all(|k| {
                (p[(k + 1) % 3] - p[k]).perp_dot(q - p[k]) <= 1e-6
            })), "background visible through perimeter at {q}");
        }
    }
    // Two caps meeting inside the row must use the very same segments.
    // Point sampling alone misses fine cracks and overlaps from opposite diagonals.
    let mut edges = std::collections::BTreeMap::new();
    for p in cap {
        let points = p.map(|v| (v * 10000.0).round().as_ivec2().to_array());
        for i in 0..3 {
            let (a, b) = (points[i], points[(i + 1) % 3]);
            if a != b {
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
    }
    for ((a, b), count) in edges {
        let mid = (IVec2::from_array(a) + IVec2::from_array(b)).as_vec2() / 20000.0;
        if (-9.8..-7.2).contains(&mid.x) && (mid.y + 3.0).abs() < 0.26 {
            assert_eq!(count, 2, "unmatched or overlapping cut surface at {mid}");
        }
    }
}

#[test]
fn cut_walls_have_a_closed_cross_section_and_stable_mask_owner() {
    use bevy::mesh::VertexAttributeValues;
    use tor_protocol::AtmosphereView;
    let mut app = app(CreatureModel::Placeholder);
    app.add_systems(Update, project_terrain.after(project));
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.actors.clear();
        fixture.0.cell_styles = vec![AtmosphereView {
            surface: Some("stone.ashlar".into()),
            form: Some("shell.coursed".into()),
            ..Default::default()
        }];
        let cell = &mut fixture.0.visible[0];
        cell.wall = true;
        cell.style = Some(0);
    }
    app.update();
    let mut game = app.world_mut().resource_mut::<Game>();
    let at = bevy_cell(IVec3::X + game.offset);
    let chunk = game.cave.build(crate::cave::chunk_of(at));
    let mesh = &chunk.styled_rock[0].1;
    let Some(VertexAttributeValues::Float32x2(owners)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
    else {
        panic!("walls have no per-triangle source column for camera cutaway")
    };
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("missing wall positions")
    };
    let mut area = 0.0;
    for (uv, tri) in owners
        .as_chunks::<3>()
        .0
        .iter()
        .zip(points.as_chunks::<3>().0)
    {
        assert_eq!(uv[0], uv[1]);
        assert_eq!(uv[1], uv[2]);
        assert_eq!(uv[0][0].floor() as i32, at.x);
        assert_eq!(uv[0][1].floor() as i32, at.z);
        if (uv[0][0].fract().abs() - 0.25).abs() < 1e-4 {
            let p = tri.map(Vec3::from_array);
            assert!(p.iter().all(|v| (v.y - (at.y as f32 - 0.15)).abs() < 1e-4));
            area += (p[1] - p[0]).cross(p[2] - p[0]).y * 0.5;
        }
    }
    assert!(
        (area - 1.0).abs() < 1e-4,
        "missing or overlapping cut-wall cap (area {area})"
    );
}

#[test]
fn rotated_occurrences_of_one_rock_keep_their_own_mesh_style_and_memory() {
    use bevy::mesh::VertexAttributeValues;
    use tor_protocol::{AtmosphereView, FaceOverrideView, RememberedMapCell};

    let mut app = app(CreatureModel::Placeholder);
    app.add_systems(Update, project_terrain.after(project));
    let walls = {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        let view = &mut fixture.0;
        view.actors.clear();
        view.cell_styles = [[0, 0, -1], [1, 0, 0]]
            .map(|gravity| AtmosphereView {
                surface: Some("stone.basalt".into()),
                form: Some("shell.coursed".into()),
                gravity: Some(gravity),
                ..Default::default()
            })
            .into();
        // Keep a unique anchor as the two sightings recede into chart memory.
        let anchor = view.visible[0].clone();
        let walls = [(2, 0), (5, 1)].map(|(x, style)| CellView {
            key: "same-rock".into(),
            position: Position { x, y: 0, z: 0 },
            wall: true,
            style: Some(style),
            visible_faces: 1 << 1,
            face_overrides: vec![FaceOverrideView {
                face: 1,
                marks: vec!["formation.lava_drip".into()],
                ..Default::default()
            }],
            ..anchor.clone()
        });
        view.visible.extend(walls.clone());
        walls
    };
    let check = |app: &App, seen| {
        let game = app.world().resource::<Game>();
        for (wall, expected) in walls.iter().zip([IVec3::Y, IVec3::NEG_X]) {
            let at = bevy_cell(ivec(wall.position));
            assert_eq!(game.cave.solids[&at].seen, seen);
            let style = game.cave.cell_styles[&at];
            assert_eq!(style.surface, crate::cave::CaveSurface::Basalt);
            assert_eq!(style.support_dir, expected, "mesh style at {at}");
        }
    };
    app.update();
    check(&app, true);
    // The same mark on +X projects farther from the overhead face at x=5
    // than from the upright wall at x=2. Sample their emitted basalt vertices.
    {
        let mut game = app.world_mut().resource_mut::<Game>();
        let chunk = game.cave.build(crate::cave::chunk_of(IVec3::X * 2));
        let (_, basalt) = chunk
            .styled_rock
            .iter()
            .find(|(surface, _)| *surface == crate::cave::CaveSurface::Basalt)
            .unwrap();
        let Some(VertexAttributeValues::Float32x3(points)) =
            basalt.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("basalt has no vertices");
        };
        let peak = |x: f32| {
            points
                .iter()
                .map(|p| p[0] - (x + 0.5))
                .filter(|&distance| (0.0..0.5).contains(&distance))
                .fold(0.0, f32::max)
        };
        assert!(peak(2.0) > 0.0 && peak(5.0) > peak(2.0) + 0.03);
    }
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.visible.truncate(1);
        // The observer moved one step. Recorded positions follow the anchor.
        fixture.0.visible[0].position.x -= 1;
        fixture.0.memory = walls
            .iter()
            .map(|wall| RememberedMapCell {
                key: wall.key.clone(),
                position: Position {
                    x: wall.position.x - 1,
                    ..wall.position
                },
                wall: true,
                material: wall.material.clone(),
                asset: None,
                object_presentation: None,
                place_hint: false,
                door: None,
                trap: None,
                stairs_up: false,
                stairs_down: false,
                ground_items: vec![],
            })
            .collect();
    }
    app.update();
    check(&app, false);
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.memory.clear();
        fixture.0.visible[0].position.x += 1;
        fixture.0.visible.extend(walls.iter().rev().cloned());
    }
    app.update();
    check(&app, true);
}

#[test]
fn chart_memory_uses_only_the_style_observed_for_that_cell() {
    use tor_protocol::{AtmosphereView, RememberedMapCell};

    let mut app = app(CreatureModel::Placeholder);
    app.add_systems(Update, project_terrain.after(project));
    let masonry = AtmosphereView {
        surface: Some("stone.ashlar".into()),
        form: Some("shell.coursed".into()),
        ..Default::default()
    };
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.actors.clear();
        let wall = &mut fixture.0.visible[0];
        wall.wall = true;
        wall.key = "plain-wall".into();
    }
    app.update();
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        let old_wall = &fixture.0.visible[0];
        let remembered = RememberedMapCell {
            key: old_wall.key.clone(),
            position: old_wall.position,
            wall: true,
            material: "stone".into(),
            asset: None,
            door: None,
            trap: None,
            object_presentation: None,
            place_hint: false,
            stairs_up: false,
            stairs_down: false,
            ground_items: vec![],
        };
        fixture.0.memory = vec![
            RememberedMapCell {
                key: "unseen-this-session".into(),
                position: Position { x: 4, y: 0, z: 0 },
                ..remembered.clone()
            },
            remembered,
        ];
        let current = &mut fixture.0.visible[0];
        current.key = "ashlar".into();
        current.position.x += 1;
        current.style = Some(0);
        fixture.0.atmosphere = Some(masonry.clone());
        fixture.0.cell_styles = vec![masonry];
    }
    app.update();
    let game = app.world().resource::<Game>();
    for x in [1, 4] {
        let pos = bevy_cell(IVec3::new(x, 0, 0) + game.offset);
        assert!(!game.cave.solids[&pos].seen);
        let style = game.cave.cell_styles.get(&pos).copied().unwrap_or_default();
        assert_eq!(
            style.surface,
            crate::cave::CaveSurface::Sculpted,
            "guessed a remembered wall style at {pos}"
        );
    }
}

#[test]
fn remembered_terrain_builds_dim_geometry_without_decorative_lighting() {
    use tor_protocol::RememberedMapCell;
    let mut app = app(CreatureModel::Placeholder);
    app.add_systems(Update, project_terrain.after(project));
    update(&mut app);
    assert!(!app
        .world()
        .resource::<Game>()
        .cave
        .solids
        .contains_key(&IVec3::new(2, 0, 2)));
    let wall = RememberedMapCell {
        object_presentation: None,
        key: "remembered-wall".into(),
        position: Position { x: 2, y: 2, z: 0 },
        wall: true,
        material: "stone".into(),
        asset: None,
        place_hint: false,
        stairs_up: false,
        stairs_down: false,
        trap: None,
        door: None,
        ground_items: vec![],
    };
    let floor = RememberedMapCell {
        object_presentation: None,
        key: "remembered-floor".into(),
        wall: false,
        position: Position { x: 3, y: 2, z: 0 },
        ..wall.clone()
    };
    app.world_mut().resource_mut::<Fixture>().0.memory = vec![wall, floor];
    update(&mut app);
    let game = app.world().resource::<Game>();
    let solid = &game.cave.solids[&IVec3::new(2, 0, 2)];
    assert!(!solid.seen && !solid.lit);
    assert!(game.cave.open.contains_key(&IVec3::new(3, 0, 2)));
    assert_eq!(
        game.cave.open[&IVec3::new(3, 0, 2)],
        lighting::Appearance::Remembered
    );
    assert!(
        !game.chunks.is_empty(),
        "remembered terrain must create renderable chunks"
    );
}

/// The single held weapon a one-figure fixture shows.
fn held_one(app: &App) -> (Entity, (ItemModel, Entity)) {
    let held = &app.world().resource::<Game>().held;
    assert_eq!(held.len(), 1, "one figure holds one weapon");
    held.iter()
        .map(|(hand, (visual, entity))| (*hand, (visual.0, *entity)))
        .next()
        .unwrap()
}

#[test]
fn other_figures_hold_their_disclosed_weapon_and_nothing_when_none_is_disclosed() {
    let mut app = app(CreatureModel::Human);
    update(&mut app);
    assert!(
        app.world().resource::<Game>().held.is_empty(),
        "no disclosed weapon, no guessed one"
    );
    app.world_mut().resource_mut::<Fixture>().0.actors[0]
        .wearing
        .weapons[0] = Some(ItemModel::Mace);
    update(&mut app);
    let (hand, (kind, model)) = held_one(&app);
    assert_eq!(kind, ItemModel::Mace);
    assert_eq!(
        app.world()
            .get::<ChildOf>(model)
            .map(|parent| parent.parent()),
        Some(hand),
        "the mace hangs from the figure's hand"
    );
    app.world_mut().resource_mut::<Fixture>().0.actors[0]
        .wearing
        .weapons[0] = None;
    update(&mut app);
    assert!(app.world().resource::<Game>().held.is_empty());
    assert!(
        app.world().get_entity(model).is_err(),
        "the mace is removed"
    );
}

#[test]
fn centaur_disclosed_weapon_replaces_its_authored_spear_without_rebuilding() {
    let mut app = app(CreatureModel::Centaur);
    app.add_systems(PostUpdate, prefer_disclosed_weapon);
    update(&mut app);
    let body = *app
        .world()
        .resource::<Game>()
        .actors
        .values()
        .next()
        .unwrap();
    let hand = app.world().resource::<Game>().hands[&body].right().unwrap();
    let visible_props = |app: &App| {
        let world = app.world();
        world
            .get::<Children>(hand)
            .unwrap()
            .iter()
            .filter(|&entity| world.get::<Visibility>(entity) != Some(&Visibility::Hidden))
            .count()
    };
    let authored = app.world().get::<Children>(hand).unwrap()[0];
    assert!(
        app.world()
            .get::<creatures::AuthoredCentaurSpear>(authored)
            .is_some(),
        "installing generated geometry must keep the cosmetic spear marker"
    );
    assert_eq!(
        visible_props(&app),
        1,
        "native Centaur has an authored spear"
    );
    for weapon in [ItemModel::Mace, ItemModel::ShortSword] {
        app.world_mut().resource_mut::<Fixture>().0.actors[0]
            .wearing
            .weapons[0] = Some(weapon);
        update(&mut app);
        assert_eq!(
            app.world().resource::<Game>().hands[&body].right(),
            Some(hand)
        );
        assert_eq!(held_one(&app).1 .0, weapon);
        assert_eq!(
            visible_props(&app),
            1,
            "only the disclosed weapon should be shown"
        );
    }
    app.world_mut().resource_mut::<Fixture>().0.actors[0]
        .wearing
        .weapons[0] = None;
    update(&mut app);
    assert_eq!(
        app.world().resource::<Game>().hands[&body].right(),
        Some(hand)
    );
    assert!(app.world().resource::<Game>().held.is_empty());
    assert_ne!(
        app.world().get::<Visibility>(authored),
        Some(&Visibility::Hidden)
    );
    assert_eq!(
        visible_props(&app),
        1,
        "restore native spear without rebuilding"
    );
}

#[test]
fn centaur_replacement_inherits_only_matching_cosmetic_motion() {
    let mut app = app(CreatureModel::Centaur);
    app.add_systems(PostUpdate, prefer_disclosed_weapon);
    update(&mut app);
    let id = app.world().resource::<Fixture>().0.actors[0].id;
    let root = app.world().resource::<Game>().actors[&id];
    let pivot = app
        .world()
        .get::<creatures::Rig>(root)
        .unwrap()
        .joint(J::CentaurSpear)
        .unwrap();
    for kind in [ItemModel::Spear, ItemModel::Staff, ItemModel::Spear] {
        app.world_mut().resource_mut::<Fixture>().0.actors[0]
            .wearing
            .weapons[0] = Some(kind);
        for angle in [0.7, -0.4, 0.0] {
            let turn = Quat::from_rotation_x(angle);
            app.world_mut()
                .get_mut::<Transform>(pivot)
                .unwrap()
                .rotation = turn;
            app.update();
            let (_, (_, prop)) = held_one(&app);
            let world = app.world();
            assert_eq!(world.get::<Visibility>(pivot), Some(&Visibility::Hidden));
            let visible = world.get::<Transform>(prop).unwrap();
            let rest = crate::props::held_transform(kind);
            let expected = if kind == ItemModel::Spear {
                Transform::from_rotation(turn) * rest
            } else {
                rest
            };
            assert!(
                visible.rotation.abs_diff_eq(expected.rotation, 1e-5),
                "{kind:?} lost the animated pose"
            );
            assert!(visible.translation.abs_diff_eq(expected.translation, 1e-5));
        }
    }
}

#[test]
fn centaur_finishing_after_death_preserves_the_last_disclosed_appearance() {
    for equipped in [false, true] {
        let mut app = app(CreatureModel::Centaur);
        app.add_systems(PostUpdate, prefer_disclosed_weapon);
        let id = {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            let actor = &mut fixture.0.actors[0];
            actor.wearing.weapons[0] = equipped.then_some(ItemModel::Staff);
            actor.id
        };
        app.world_mut().run_system_cached(project).unwrap();
        let root = app.world().resource::<Game>().actors[&id];
        assert!(app
            .world()
            .get::<creatures::loading::PendingModel>(root)
            .is_some());
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            fixture.0.actors.clear();
            fixture.0.events.push(Happening::Died(id));
        }
        update(&mut app);
        let world = app.world();
        let game = world.resource::<Game>();
        assert_eq!(game.dying[0].entity, root);
        assert!(!game.hands.contains_key(&root));
        assert!(game.held.is_empty());
        let cosmetic = world
            .get::<creatures::Rig>(root)
            .unwrap()
            .joint(J::CentaurSpear)
            .unwrap();
        assert_eq!(
            world.get::<Visibility>(cosmetic) == Some(&Visibility::Hidden),
            equipped,
            "late geometry changed the fallen figure's appearance"
        );
    }
}

#[test]
fn centaur_fall_does_not_replace_removed_equipment_with_a_decorative_spear() {
    for weapon in [None, Some(ItemModel::Mace)] {
        let mut app = app(CreatureModel::Centaur);
        app.add_systems(Update, react.after(creatures::loading::poll))
            .add_systems(PostUpdate, prefer_disclosed_weapon);
        let id = {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            fixture.0.actors[0].wearing.weapons[0] = weapon;
            fixture.0.actors[0].id
        };
        update(&mut app);
        let game = app.world().resource::<Game>();
        let body = game.actors[&id];
        let hand = game.hands[&body].right().unwrap();
        let spear = app
            .world()
            .get::<creatures::Rig>(body)
            .unwrap()
            .joint(J::CentaurSpear)
            .unwrap();
        let held = game.held.get(&hand).map(|(_, prop)| *prop);
        assert_eq!(held.is_some(), weapon.is_some());
        let expected = if weapon.is_some() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        assert_eq!(app.world().get::<Visibility>(spear), Some(&expected));

        let drop_id = tor_protocol::ItemTarget::from_digest([91; 32]);
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            let actor = fixture.0.actors.pop().unwrap();
            fixture.0.events.push(Happening::Died(id));
            if let Some(model) = weapon {
                fixture.0.items.push(tor_client_3d_model::GroundItem {
                    surface: ItemSurface::Neutral,
                    corpse_seed: None,
                    corpse_gender: None,
                    corpse_model: CreatureModel::Placeholder,
                    model,
                    id: drop_id,
                    name: "mace".into(),
                    class: ItemClass::Weapon,
                    quantity: 1,
                    description: String::new(),
                    position: actor.position,
                    reachable: true,
                });
            }
        }
        update(&mut app);
        let game = app.world().resource::<Game>();
        assert_eq!(game.dying[0].entity, body);
        assert_eq!(game.items.len(), usize::from(weapon.is_some()));
        if let Some(drop) = game.items.first() {
            assert!(matches!(
                app.world().get::<crate::picking::Pick>(*drop).unwrap().0,
                tor_client_3d_model::Focus::Item(target) if target == drop_id
            ));
        }
        assert!(app.world().get::<Anim>(body).unwrap().dead.is_some());
        assert!(game.held.is_empty());
        assert!(held.is_none_or(|prop| app.world().get_entity(prop).is_err()));
        assert_eq!(
            app.world().get::<Visibility>(spear),
            Some(&expected),
            "the falling body must not acquire a spear it didn't show when alive"
        );
    }
}

#[test]
fn cosmetic_item_models_never_reuse_real_corpse_rigs_or_acquire_cell_picks() {
    use tor_protocol::ItemTarget;
    for model in [ItemModel::Potion, ItemModel::Stairs] {
        let mut app = app(CreatureModel::Placeholder);
        let id = ItemTarget::from_digest([84; 32]);
        app.world_mut()
            .resource_mut::<Fixture>()
            .0
            .items
            .push(tor_client_3d_model::GroundItem {
                surface: tor_client_3d_model::ItemSurface::Neutral,
                corpse_seed: None,
                corpse_gender: None,
                corpse_model: CreatureModel::Placeholder,
                model,
                id,
                name: "sampled object".into(),
                class: ItemClass::Corpse,
                quantity: 1,
                description: String::new(),
                position: Position { x: 1, y: 0, z: 0 },
                reachable: true,
            });
        update(&mut app);
        let game = app.world().resource::<Game>();
        assert!(
            game.corpses.is_empty(),
            "real corpse class cannot override cosmetic model"
        );
        assert_eq!(game.items.len(), 1);
        assert!(
            matches!(app.world().get::<crate::picking::Pick>(game.items[0]).unwrap().0,
            tor_client_3d_model::Focus::Item(target) if target == id)
        );
    }
}

#[test]
fn unknown_stair_recipe_changes_scene_models_and_cure_restores_real_stairs() {
    use tor_protocol::{ObjectPresentation, ObjectPresentationKind};
    let mut app = app(CreatureModel::Placeholder);
    let at = Position { x: 2, y: 0, z: 0 };
    let mut stair = app.world().resource::<Fixture>().0.visible[0].clone();
    stair.position = at;
    stair.key = "actual-stairs".into();
    stair.stairs_up = true;
    app.world_mut()
        .resource_mut::<Fixture>()
        .0
        .visible
        .push(stair);
    app.add_systems(Update, project_terrain.after(project));
    update(&mut app);
    let old = app.world().resource::<Game>().cells[&ivec(at)].0;
    assert!(matches!(
        app.world().resource::<Game>().cells[&ivec(at)].1,
        CellLook::StairsUp(_)
    ));
    for (kind, model) in [
        (
            ObjectPresentationKind::Item {
                class: ItemClass::Potion,
            },
            ItemModel::Potion,
        ),
        (ObjectPresentationKind::Stairs, ItemModel::Stairs),
    ] {
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            fixture.0.visible[1].object_presentation = Some(ObjectPresentation {
                name: "sampled appearance".into(),
                asset: None,
                kind,
            });
            fixture.0.object_models.insert(at, model);
        }
        update(&mut app);
        let game = app.world().resource::<Game>();
        let (entity, look, _) = game.cells[&ivec(at)];
        assert!(matches!(look, CellLook::Object(selected) if selected == model));
        assert!(!app.world().entities().contains(old));
        assert!(
            matches!(app.world().get::<crate::picking::Pick>(entity).unwrap().0,
            tor_client_3d_model::Focus::Cell(position) if position == at)
        );
        let source = &app.world().resource::<Fixture>().0.visible[1];
        assert!(source.stairs_up && !source.stairs_down && !source.wall);
    }
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.visible[1].object_presentation = None;
        fixture.0.object_models.remove(&at);
    }
    update(&mut app);
    assert!(matches!(
        app.world().resource::<Game>().cells[&ivec(at)].1,
        CellLook::StairsUp(_)
    ));
}

#[test]
fn ordinary_corpse_rig_and_real_pick_return_after_a_cosmetic_item_is_cured() {
    use tor_protocol::{AppearanceSeed, ItemTarget};
    let mut app = app(CreatureModel::Placeholder);
    let id = ItemTarget::from_digest([93; 32]);
    let seed = AppearanceSeed::from_digest([94; 32]);
    let corpse = tor_client_3d_model::GroundItem {
        surface: tor_client_3d_model::ItemSurface::Neutral,
        corpse_seed: Some(seed),
        corpse_gender: None,
        corpse_model: CreatureModel::Equine,
        model: ItemModel::Corpse,
        id,
        name: "authored remains".into(),
        class: ItemClass::Corpse,
        quantity: 1,
        description: String::new(),
        position: Position { x: 1, y: 0, z: 0 },
        reachable: true,
    };
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.actors.clear();
        fixture.0.items = vec![corpse.clone()];
    }
    update(&mut app);
    let initial = app.world().resource::<Game>().corpses[&id].entity;
    for step in 0..3 {
        if step == 1 {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            fixture.0.items[0].model = ItemModel::Potion;
            fixture.0.items[0].corpse_model = CreatureModel::Placeholder;
            fixture.0.items[0].corpse_seed = None;
        } else if step == 2 {
            app.world_mut().resource_mut::<Fixture>().0.items[0] = corpse.clone();
        }
        update(&mut app);
        let game = app.world().resource::<Game>();
        let entity = if step == 1 {
            assert!(game.corpses.is_empty());
            assert!(!app.world().entities().contains(initial));
            assert_eq!(game.items.len(), 1);
            game.items[0]
        } else {
            assert!(
                game.items.is_empty(),
                "ordinary corpse uses a rig, not a generic prop"
            );
            let body = &game.corpses[&id];
            assert_eq!(body.appearance.model, CreatureModel::Equine);
            assert_eq!(body.appearance.seed, Some(seed));
            let rig = app.world().get::<creatures::Rig>(body.entity).unwrap();
            assert_eq!(rig.plan, creatures::Plan::Quadruped);
            // Equine's head is articulated at Snout, unlike the Head joint in
            // the humanoid corpse fixture above. Check its actual body plan.
            for joint in [
                J::Body,
                J::Neck,
                J::Snout,
                J::HoofFL,
                J::HoofFR,
                J::HoofBL,
                J::HoofBR,
            ] {
                assert!(
                    rig.joint(joint)
                        .is_some_and(|entity| app.world().entities().contains(entity)),
                    "equine corpse must retain its live {joint:?} articulation"
                );
            }
            if step == 0 {
                assert_eq!(body.entity, initial, "unchanged corpse retains its rig");
            }
            body.entity
        };
        assert!(
            matches!(app.world().get::<crate::picking::Pick>(entity).unwrap().0,
            tor_client_3d_model::Focus::Item(target) if target == id)
        );
    }
}

#[test]
fn live_sword_swaps_align_handles_and_clear_unequipped_meshes() {
    let mut app = app(CreatureModel::Human);
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.actors[0].is_self = true;
        fixture.0.inventory.push(tor_client_3d_model::Carried {
            surface: tor_client_3d_model::ItemSurface::Neutral,
            model: ItemModel::Greatsword,
            id: tor_protocol::ItemTarget::from_digest([87; 32]),
            name: "test sword".into(),
            class: ItemClass::Weapon,
            quantity: 1,
            description: String::new(),
            equipped: Some("hand".into()),
            can_equip: true,
            drinkable: false,
            edible: false,
            portable_light: None,
            readable: false,
            device: None,
            launch_range: None,
            throw_range: None,
        });
    }
    let mut previous = None;
    for (kind, scale) in [(ItemModel::Greatsword, 1.0), (ItemModel::ShortSword, 0.62)] {
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            fixture.0.inventory[0].model = kind;
            fixture.0.actors[0].wearing.weapons[0] = Some(kind);
        }
        update(&mut app);
        let (hand, (actual, entity)) = held_one(&app);
        assert_eq!(actual, kind);
        let held = app.world().get::<Transform>(entity).unwrap();
        // Independent authored handle midpoint, checked against the transform
        // actually spawned by live inventory presentation, not just a helper.
        let center = Vec3::new(-0.3175, 0.03, 0.0) * scale;
        assert!(
            held.transform_point(center)
                .distance(Vec3::new(-0.03, -0.02, 0.0))
                < 0.0001
        );
        assert!(app.world().get::<Transform>(hand).is_some());
        if let Some(old) = previous {
            assert!(
                app.world().get_entity(old).is_err(),
                "swapped weapon must be removed"
            );
        }
        previous = Some(entity);
        update(&mut app);
        assert_eq!(
            held_one(&app).1 .1,
            entity,
            "unchanged loadout must retain the visible entity"
        );
    }
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.inventory[0].equipped = None;
        fixture.0.actors[0].wearing.weapons[0] = None;
    }
    update(&mut app);
    assert!(app.world().resource::<Game>().held.is_empty());
    assert!(app.world().get_entity(previous.unwrap()).is_err());
}

#[test]
fn worn_gear_changes_do_not_snap_a_walking_body_to_its_goal() {
    use crate::playback::{Path, Pose};

    let mut app = app(CreatureModel::Human);
    app.world_mut()
        .insert_resource(creatures::loading::ModelLoading::blocked_for_tests());
    app.update();
    let world = app.world_mut();
    let id = world.resource::<Fixture>().0.actors[0].id;
    let old = world.resource::<Game>().actors[&id];
    let from = stand(IVec3::X);
    let goal = stand(IVec3::X * 2);
    let mut body = world.get_mut::<ActorBody>(old).unwrap();
    body.goal = goal;
    body.walk.push(Path {
        from,
        to: goal,
        start: 1.0,
        end: 2.0,
        span: (0, 0),
        skips: 0,
        own_frame: None,
    });
    let mid = from.lerp(goal, 0.5);
    assert_eq!(body.walk.at(1.5, 0), Pose::At(mid));
    world.get_mut::<Transform>(old).unwrap().translation = mid;
    {
        let mut anim = world.get_mut::<Anim>(old).unwrap();
        anim.yaw = 1.23;
        anim.target_yaw = Some(2.34);
        anim.action = Some((creatures::Move::Strike, 0.27));
    }
    {
        let mut fixture = world.resource_mut::<Fixture>();
        fixture.0.actors[0].position.x = 2;
        fixture.0.actors[0].wearing.body = Some(ItemModel::RingMail);
    }

    app.update();
    let world = app.world_mut();
    let fresh = world.resource::<Game>().actors[&id];
    assert_ne!(
        fresh, old,
        "the disclosed outfit must still replace the rig"
    );
    let anim = world.get::<Anim>(fresh).unwrap();
    assert_eq!(anim.yaw, 1.23);
    assert_eq!(anim.target_yaw, Some(2.34));
    assert_eq!(anim.action, Some((creatures::Move::Strike, 0.27)));
    assert_eq!(world.get::<ActorBody>(fresh).unwrap().goal, goal);
    assert_eq!(
        world.get::<Transform>(fresh).unwrap().translation,
        mid,
        "replacing worn equipment must not move the body ahead of playback"
    );
    assert_eq!(
        world.get_mut::<ActorBody>(fresh).unwrap().walk.at(1.75, 0),
        Pose::At(from.lerp(goal, 0.75)),
        "the replacement rig must continue the already accepted leg"
    );

    // A new stream epoch has no claim on the previous presentation path.
    world.resource_mut::<Fixture>().0.context.epoch += 1;
    app.update();
    let world = app.world();
    let reset = world.resource::<Game>().actors[&id];
    assert_ne!(reset, fresh);
    assert_eq!(world.get::<Transform>(reset).unwrap().translation, goal);
    assert!(!world.get::<ActorBody>(reset).unwrap().walk.walking());
}

#[test]
fn skeletal_glove_refits_keep_a_walking_actor_and_its_sword() {
    use crate::playback::{Path, Pose};
    use tor_client_3d_model::WearableLook;

    let mut app = app(CreatureModel::Skeleton);
    app.world_mut().resource_mut::<Fixture>().0.actors[0]
        .wearing
        .weapons[0] = Some(ItemModel::LongSword);
    update(&mut app);

    let id = app.world().resource::<Fixture>().0.actors[0].id;
    let mut current = app.world().resource::<Game>().actors[&id];
    let (hand, (kind, mut sword)) = held_one(&app);
    assert_eq!(kind, ItemModel::LongSword);
    let grip_scale = app.world().get::<Transform>(hand).unwrap().scale;
    let sword_at = *app.world().get::<Transform>(sword).unwrap();
    let from = stand(IVec3::X);
    let goal = stand(IVec3::X * 2);
    let mid = from.lerp(goal, 0.5);
    {
        let world = app.world_mut();
        let mut body = world.get_mut::<ActorBody>(current).unwrap();
        body.goal = goal;
        body.walk.push(Path {
            from,
            to: goal,
            start: 1.0,
            end: 2.0,
            span: (0, 0),
            skips: 0,
            own_frame: None,
        });
        assert_eq!(body.walk.at(1.5, 0), Pose::At(mid));
        world.get_mut::<Transform>(current).unwrap().translation = mid;
        let mut anim = world.get_mut::<Anim>(current).unwrap();
        anim.yaw = 1.23;
        anim.target_yaw = Some(2.34);
        anim.action = Some((creatures::Move::Strike, 0.27));
        world.resource_mut::<Fixture>().0.actors[0].position.x = 2;
    }
    for equipped in [true, false] {
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            let wearing = &mut fixture.0.actors[0].wearing;
            wearing.hands = equipped.then_some(ItemModel::LeatherArmor);
            wearing.hands_look = equipped.then_some(WearableLook::RidingGloves);
        }
        update(&mut app);
        let fresh = app.world().resource::<Game>().actors[&id];
        assert_ne!(fresh, current, "equipment really replaced the rig");
        assert!(app.world().get_entity(current).is_err());
        assert!(app.world().get_entity(sword).is_err(), "old sword removed");
        let (hand, (kind, next_sword)) = held_one(&app);
        assert_eq!(kind, ItemModel::LongSword);
        let world = app.world_mut();
        assert_eq!(world.resource::<Game>().hands[&fresh].right(), Some(hand));
        assert_eq!(world.get::<ChildOf>(next_sword).unwrap().parent(), hand);
        assert_eq!(world.get::<Transform>(hand).unwrap().scale, grip_scale);
        assert_eq!(*world.get::<Transform>(next_sword).unwrap(), sword_at);
        let anim = world.get::<Anim>(fresh).unwrap();
        assert_eq!(anim.yaw, 1.23);
        assert_eq!(anim.target_yaw, Some(2.34));
        assert_eq!(anim.action, Some((creatures::Move::Strike, 0.27)));
        assert_eq!(world.get::<Transform>(fresh).unwrap().translation, mid);
        assert_eq!(world.get::<ActorBody>(fresh).unwrap().goal, goal);
        assert_eq!(
            world.get_mut::<ActorBody>(fresh).unwrap().walk.at(1.75, 0),
            Pose::At(from.lerp(goal, 0.75)),
        );
        current = fresh;
        sword = next_sword;
    }
}

#[test]
fn livery_swap_keeps_the_uniform_and_changes_the_held_shield() {
    use tor_protocol::livery::Livery;
    let mut app = app(CreatureModel::Sentinel);
    let mut render = |shield| {
        app.world_mut().resource_mut::<Fixture>().0.actors[0].wearing =
            tor_client_3d_model::Wearing {
                guard_livery: Some(Livery::ROYAL),
                shield: Some(ItemModel::Shield),
                shield_livery: Some(shield),
                ..Default::default()
            };
        update(&mut app);
        let entity = *app
            .world()
            .resource::<Game>()
            .actors
            .values()
            .next()
            .unwrap();
        let body = app.world().get::<ActorBody>(entity).unwrap();
        assert_eq!(body.appearance.livery, Some(Livery::ROYAL));
        (entity, body.appearance_key.clone())
    };
    let issued = render(Livery::ROYAL);
    let captured = render(Livery::CRIMSON);
    assert_eq!(
        issued.0, captured.0,
        "changing shield paint must retain the live actor"
    );
    assert_ne!(issued.1, captured.1);
    assert_eq!(captured, render(Livery::CRIMSON));
}

#[test]
fn disclosed_equipment_changes_rebuild_the_rig_and_removal_restores_the_costume() {
    let mut app = app(CreatureModel::Human);
    let rendered = |app: &mut App, wearing: tor_client_3d_model::Wearing| {
        app.world_mut().resource_mut::<Fixture>().0.actors[0].wearing = wearing;
        update(app);
        let entity = *app
            .world()
            .resource::<Game>()
            .actors
            .values()
            .next()
            .unwrap();
        let key = app
            .world()
            .get::<ActorBody>(entity)
            .unwrap()
            .appearance_key
            .clone();
        (entity, key)
    };
    let (plain, costume) = rendered(&mut app, Default::default());
    let armoured = tor_client_3d_model::Wearing {
        body: Some(tor_client_3d_model::ItemModel::RingMail),
        ..Default::default()
    };
    let (rebuilt, worn) = rendered(&mut app, armoured);
    assert_ne!(rebuilt, plain, "a disclosed change rebuilds the rig");
    assert_ne!(worn, costume, "the worn piece is part of the composition");
    let (same, again) = rendered(&mut app, armoured);
    assert_eq!(
        (same, &again),
        (rebuilt, &worn),
        "an unchanged view reuses it"
    );
    let (_, restored) = rendered(&mut app, Default::default());
    assert_eq!(restored, costume, "removal restores the body's own costume");
}

#[test]
fn mixed_disclosed_gear_refits_the_boots_when_only_plate_is_removed() {
    use bevy::mesh::VertexAttributeValues;
    use tor_client_3d_model::{WearableLook, Wearing};

    let mut app = app(CreatureModel::Human);
    let apply = |app: &mut App, wearing: Wearing, names: &[&str]| {
        app.world_mut().resource_mut::<Fixture>().0.actors[0].wearing = wearing;
        update(app);
        let world = app.world();
        let entity = *world.resource::<Game>().actors.values().next().unwrap();
        let body = world.get::<ActorBody>(entity).unwrap();
        let mut equipment = creatures::Equipment::default();
        for name in names {
            equipment.select(name).unwrap();
        }
        assert_eq!(
            body.appearance_key,
            Look::of(
                CreatureModel::Human,
                creatures::individual(body.appearance.seed)
            )
            .equipped(equipment)
            .key,
            "live visible identity must match the same selected gear"
        );
        let rig = world.get::<creatures::Rig>(entity).expect("live actor rig");
        let shin = rig.joint(creatures::J::ShinL).expect("human shin");
        let mats = &world.resource::<PropLibrary>().materials;
        let meshes = world.resource::<Assets<Mesh>>();
        let bounds = |material| {
            let mut ymin = f32::INFINITY;
            let mut ymax = f32::NEG_INFINITY;
            for child in world.get::<Children>(shin).unwrap().iter() {
                if world
                    .get::<MeshMaterial3d<StandardMaterial>>(child)
                    .map(|m| m.0.id())
                    != Some(material)
                {
                    continue;
                }
                let mesh = meshes.get(&world.get::<Mesh3d>(child).unwrap().0).unwrap();
                let Some(VertexAttributeValues::Float32x3(points)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("emitted mesh positions");
                };
                let local = world.get::<Transform>(child).unwrap().compute_affine();
                for point in points {
                    let y = local.transform_point3(Vec3::from(*point)).y;
                    ymin = ymin.min(y);
                    ymax = ymax.max(y);
                }
            }
            (ymin, ymax)
        };
        (entity, bounds(mats.metal().id()), bounds(mats.satin().id()))
    };

    let shirt = Wearing {
        shirt_look: Some(WearableLook::HawaiianShirt),
        ..Wearing::default()
    };
    let plate = Wearing {
        body: Some(ItemModel::PlateMail),
        ..shirt
    };
    let both = Wearing {
        feet: Some(ItemModel::RingMail),
        feet_look: Some(WearableLook::RidingBoots),
        ..plate
    };
    let (shirt_rig, _, _) = apply(&mut app, shirt, &["hawaiian-shirt"]);
    let (plate_rig, _, _) = apply(&mut app, plate, &["hawaiian-shirt", "plate-mail"]);
    assert_ne!(shirt_rig, plate_rig);
    let choices = &["hawaiian-shirt", "plate-mail", "riding-boots"];
    let (mixed_rig, knee, shaft) = apply(&mut app, both, choices);
    assert_ne!(plate_rig, mixed_rig);
    assert!(knee.0.is_finite() && shaft.1.is_finite() && shaft.1 < knee.0);
    assert_eq!(
        apply(&mut app, both, choices).0,
        mixed_rig,
        "unchanged view reuses the rig"
    );

    let unarmored = Wearing { body: None, ..both };
    let choices = &["hawaiian-shirt", "riding-boots"];
    let (new_rig, no_knee, tall) = apply(&mut app, unarmored, choices);
    assert_ne!(new_rig, mixed_rig);
    assert!(no_knee.0.is_infinite());
    assert!(
        tall.1 > shaft.1 + 0.010,
        "shaft regains its height without armor"
    );
    assert!((tall.0 - shaft.0).abs() < 1e-6, "ankle stays seated");
    assert_eq!(apply(&mut app, unarmored, choices).0, new_rig);
}

#[test]
fn a_weapon_change_alone_keeps_the_rig() {
    let mut app = app(CreatureModel::Human);
    update(&mut app);
    let body = |app: &App| {
        *app.world()
            .resource::<Game>()
            .actors
            .values()
            .next()
            .unwrap()
    };
    let before = body(&app);
    app.world_mut().resource_mut::<Fixture>().0.actors[0]
        .wearing
        .weapons[0] = Some(ItemModel::ShortSword);
    update(&mut app);
    assert_eq!(body(&app), before, "only the hand's prop changes");
    assert_eq!(held_one(&app).1 .0, ItemModel::ShortSword);
}

#[test]
fn a_discovered_trap_is_drawn_and_redrawn_once_its_family_is_known() {
    let mut app = app(CreatureModel::Placeholder);
    app.add_systems(Update, project_terrain.after(project));
    let at = Position { x: 2, y: 0, z: 0 };
    let mut floor = app.world().resource::<Fixture>().0.visible[0].clone();
    floor.position = at;
    floor.key = "trap-floor".into();
    floor.trap = Some(tor_protocol::TrapView {
        id: tor_protocol::TrapTarget::from_digest([51; 32]),
        family: None,
        reachable: false,
    });
    app.world_mut()
        .resource_mut::<Fixture>()
        .0
        .visible
        .push(floor);
    update(&mut app);
    let (first, look, _) = app.world().resource::<Game>().cells[&ivec(at)];
    assert!(matches!(look, CellLook::Trap(None, _)));
    app.world_mut().resource_mut::<Fixture>().0.visible[1]
        .trap
        .as_mut()
        .unwrap()
        .family = Some(tor_protocol::TrapFamily::Teleport);
    update(&mut app);
    let (second, look, _) = app.world().resource::<Game>().cells[&ivec(at)];
    assert!(matches!(
        look,
        CellLook::Trap(Some(tor_protocol::TrapFamily::Teleport), _)
    ));
    assert_ne!(first, second, "the identified trap is redrawn");
    assert!(!app.world().entities().contains(first));
}

/// Existing scene contracts assert a fully prepared scene. Waiting belongs to
/// this fixture driver; production only polls the worker once per update.
fn update(app: &mut App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        app.update();
        if app
            .world_mut()
            .query::<&creatures::loading::PendingModel>()
            .iter(app.world())
            .next()
            .is_none()
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "model preparation timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(
        app.world_mut()
            .query::<&creatures::loading::LoadFailed>()
            .iter(app.world())
            .count(),
        0
    );
}

#[test]
fn small_ground_groups_have_distinct_bounded_slots_and_larger_loot_keeps_scale() {
    for count in 1..=4 {
        let slots: Vec<_> = (0..count).map(|i| ground_item_spread(i, count)).collect();
        for (i, p) in slots.iter().enumerate() {
            assert!(p.x.abs() <= 0.23 && p.z.abs() <= 0.23 && p.y == 0.0);
            for q in &slots[i + 1..] {
                assert!(p.distance(*q) >= 0.45);
            }
        }
    }
    assert!(ground_item_scale(ItemModel::Coins) > ITEM_SCALE);
    assert!(ground_item_scale(ItemModel::Ring) > ground_item_scale(ItemModel::Coins));
    assert_eq!(ground_item_scale(ItemModel::ShortSword), ITEM_SCALE);
    assert_eq!(ground_item_scale(ItemModel::LeatherArmor), ITEM_SCALE);
}

#[test]
fn ground_stack_scene_transitions_preserve_disclosed_targets_and_remove_old_roots() {
    use tor_protocol::ItemTarget;
    let mut app = app(CreatureModel::Placeholder);
    let at = Position { x: 1, y: 0, z: 0 };
    let items: Vec<_> = (1..=6)
        .map(|i| tor_client_3d_model::GroundItem {
            surface: tor_client_3d_model::ItemSurface::Neutral,
            corpse_seed: None,
            corpse_gender: None,
            corpse_model: CreatureModel::Placeholder,
            model: [ItemModel::Coins, ItemModel::Ring, ItemModel::Scroll][i as usize % 3],
            id: ItemTarget::from_digest([i; 32]),
            name: format!("disclosed {i}"),
            class: ItemClass::Potion,
            quantity: 100,
            description: String::new(),
            position: at,
            reachable: true,
        })
        .collect();
    app.world_mut().resource_mut::<Fixture>().0.items = items[..4].to_vec();
    update(&mut app);
    let small = app.world().resource::<Game>().items.clone();
    assert_eq!(small.len(), 4);
    for e in &small {
        assert!(matches!(
            app.world().get::<crate::picking::Pick>(*e).unwrap().0,
            tor_client_3d_model::Focus::Item(_)
        ));
    }
    let before: Vec<_> = small
        .iter()
        .map(|e| {
            (
                match app.world().get::<crate::picking::Pick>(*e).unwrap().0 {
                    tor_client_3d_model::Focus::Item(id) => id,
                    _ => panic!("individual item target"),
                },
                *app.world().get::<Transform>(*e).unwrap(),
            )
        })
        .collect();
    app.world_mut().resource_mut::<Fixture>().0.items.reverse();
    update(&mut app);
    let after: Vec<_> = app
        .world()
        .resource::<Game>()
        .items
        .iter()
        .map(|e| {
            (
                match app.world().get::<crate::picking::Pick>(*e).unwrap().0 {
                    tor_client_3d_model::Focus::Item(id) => id,
                    _ => panic!("individual item target"),
                },
                *app.world().get::<Transform>(*e).unwrap(),
            )
        })
        .collect();
    assert_eq!(
        before, after,
        "server order does not move individual targets"
    );
    app.world_mut().resource_mut::<Fixture>().0.items = items;
    update(&mut app);
    assert!(small.iter().all(|e| !app.world().entities().contains(*e)));
    let pile = app.world().resource::<Game>().items.clone();
    assert_eq!(pile.len(), 1);
    assert!(
        matches!(app.world().get::<crate::picking::Pick>(pile[0]).unwrap().0,
        tor_client_3d_model::Focus::Cell(cell) if cell == at)
    );
    assert_eq!(
        *app.world().get::<lighting::Appearance>(pile[0]).unwrap(),
        lighting::disclosed(&app.world().resource::<Fixture>().0, at)
    );
    app.world_mut()
        .resource_mut::<Fixture>()
        .0
        .items
        .truncate(2);
    update(&mut app);
    assert_eq!(app.world().resource::<Game>().items.len(), 2);
    assert!(!app.world().entities().contains(pile[0]));
    app.world_mut().resource_mut::<Fixture>().0.items.clear();
    update(&mut app);
    assert!(app.world().resource::<Game>().items.is_empty());
}

#[test]
fn pile_representatives_are_bounded_and_independent_of_observation_or_fixture_order() {
    let kinds = [
        ItemModel::Ring,
        ItemModel::Coins,
        ItemModel::Scroll,
        ItemModel::Potion,
        ItemModel::Coins,
    ];
    let kinds = kinds.map(|kind| (kind, ItemSurface::Neutral));
    let mut reverse = kinds.to_vec();
    reverse.reverse();
    assert_eq!(pile_representatives(&kinds), pile_representatives(&reverse));
    assert_eq!(pile_representatives(&kinds).len(), 3);
    assert!(pile_representatives(&kinds)
        .iter()
        .all(|k| kinds.contains(k)));
}

#[test]
fn disclosed_equipped_devices_render_for_self_and_clear_when_removed() {
    let mut app = app(CreatureModel::Human);
    {
        let mut view = app.world_mut().resource_mut::<Fixture>();
        view.0.actors[0].is_self = true;
        view.0.inventory.push(tor_client_3d_model::Carried {
            surface: tor_client_3d_model::ItemSurface::Neutral,
            model: ItemModel::Wand,
            id: tor_protocol::ItemTarget::from_digest([90; 32]),
            name: "unknown device".into(),
            class: ItemClass::Wand,
            quantity: 1,
            description: String::new(),
            equipped: Some("hand".into()),
            can_equip: true,
            drinkable: false,
            edible: false,
            portable_light: None,
            readable: false,
            device: None,
            launch_range: None,
            throw_range: None,
        });
    }
    for kind in [ItemModel::Wand, ItemModel::Staff] {
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            fixture.0.inventory[0].model = kind;
            fixture.0.actors[0].wearing.weapons[0] = Some(kind);
        }
        update(&mut app);
        assert_eq!(
            app.world().resource::<Game>().held.len(),
            1,
            "disclosed equipped device must be visible"
        );
        assert_eq!(held_one(&app).1 .0, kind);
        let before = held_one(&app).1 .1;
        app.world_mut().resource_mut::<Fixture>().0.inventory[0].name =
            "newly identified effect".into();
        update(&mut app);
        assert_eq!(
            held_one(&app).1 .1,
            before,
            "identity label must not rebuild held art"
        );
        let surface = if kind == ItemModel::Wand {
            ItemSurface::Wand(2)
        } else {
            ItemSurface::Staff(3)
        };
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            fixture.0.inventory[0].surface = surface;
            fixture.0.actors[0].wearing.weapon_surfaces[0] = surface;
        }
        update(&mut app);
        assert_ne!(
            held_one(&app).1 .1,
            before,
            "different public appearance must update held art"
        );
        let after = held_one(&app).1 .1;
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            fixture.0.actors[0].is_self = false;
            fixture.0.actors[0].wearing.weapons[0] = Some(kind);
            fixture.0.actors[0].wearing.weapon_surfaces[0] = surface;
        }
        update(&mut app);
        assert_eq!(
            held_one(&app).1 .1,
            after,
            "same disclosed worn appearance reuses held art"
        );
        app.world_mut().resource_mut::<Fixture>().0.actors[0].is_self = true;
    }
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.inventory[0].equipped = None;
        fixture.0.actors[0].wearing.weapons[0] = None;
    }
    update(&mut app);
    assert!(app.world().resource::<Game>().held.is_empty());
}

#[test]
fn both_grips_use_the_same_sockets_for_owner_and_observers() {
    let mut app = app(CreatureModel::Human);
    for own in [true, false] {
        {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            let actor = &mut fixture.0.actors[0];
            actor.is_self = own;
            actor.wearing.weapons = [Some(ItemModel::Mace), Some(ItemModel::Wand)];
            actor.wearing.weapon_surfaces = [ItemSurface::Neutral, ItemSurface::Wand(2)];
        }
        update(&mut app);
        let game = app.world().resource::<Game>();
        let body = *game.actors.values().next().unwrap();
        let grips = game.hands[&body];
        let right = grips.0[0].unwrap();
        let left = grips.0[1].unwrap();
        assert_eq!(game.held[&right].0, (ItemModel::Mace, ItemSurface::Neutral));
        assert_eq!(game.held[&left].0, (ItemModel::Wand, ItemSurface::Wand(2)));
        let secondary = game.held[&left].1;
        app.world_mut().resource_mut::<Fixture>().0.actors[0]
            .wearing
            .weapons[0] = None;
        update(&mut app);
        let game = app.world().resource::<Game>();
        assert!(!game.held.contains_key(&right));
        assert_eq!(
            game.held[&left].1, secondary,
            "an unchanged secondary stays in its own grip"
        );
        assert_eq!(game.held.len(), 1);
    }
}

#[test]
fn both_disclosed_grips_clear_on_departure_and_death() {
    let mut app = app(CreatureModel::Human);
    let mut actor = {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.actors[0].wearing.weapons = [Some(ItemModel::Mace), Some(ItemModel::ShortSword)];
        fixture.0.actors[0].clone()
    };
    update(&mut app);
    assert_eq!(app.world().resource::<Game>().held.len(), 2);
    app.world_mut().resource_mut::<Fixture>().0.actors.clear();
    update(&mut app);
    assert!(app.world().resource::<Game>().held.is_empty());
    actor.position.x += 1;
    app.world_mut()
        .resource_mut::<Fixture>()
        .0
        .actors
        .push(actor.clone());
    update(&mut app);
    assert_eq!(app.world().resource::<Game>().held.len(), 2);
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.actors.clear();
        fixture.0.events.push(Happening::Died(actor.id));
    }
    update(&mut app);
    assert!(app.world().resource::<Game>().held.is_empty());
}

#[test]
fn identifying_or_recounting_a_ground_item_does_not_change_its_pose() {
    let mut app = app(CreatureModel::Placeholder);
    let id = tor_protocol::ItemTarget::from_digest([86; 32]);
    app.world_mut()
        .resource_mut::<Fixture>()
        .0
        .items
        .push(tor_client_3d_model::GroundItem {
            surface: ItemSurface::Potion(3),
            model: ItemModel::Potion,
            id,
            name: "azure potion".into(),
            class: ItemClass::Potion,
            quantity: 1,
            description: "An unidentified azure potion.".into(),
            position: Position { x: 1, y: 0, z: 0 },
            reachable: true,
            corpse_seed: None,
            corpse_gender: None,
            corpse_model: CreatureModel::Placeholder,
        });
    update(&mut app);
    let root = app.world().resource::<Game>().items[0];
    let before = *app.world().get::<Transform>(root).unwrap();
    assert!(
        matches!(app.world().get::<crate::picking::Pick>(root).unwrap().0,
        tor_client_3d_model::Focus::Item(target) if target == id)
    );
    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.items[0].name = "potion of healing".into();
        fixture.0.items[0].description = "The effect is now identified.".into();
    }
    update(&mut app);
    let identified = app.world().resource::<Game>().items[0];
    assert_eq!(
        *app.world().get::<Transform>(identified).unwrap(),
        before,
        "identification changes text, not the persistent appearance or orientation"
    );
    assert_eq!(
        app.world().resource::<Fixture>().0.items[0].surface,
        ItemSurface::Potion(3)
    );
    app.world_mut().resource_mut::<Fixture>().0.items[0].quantity = 143;
    update(&mut app);
    let recounted = app.world().resource::<Game>().items[0];
    assert_eq!(
        *app.world().get::<Transform>(recounted).unwrap(),
        before,
        "counting the same stack must not rotate or move it"
    );
    assert!(
        matches!(app.world().get::<crate::picking::Pick>(recounted).unwrap().0,
        tor_client_3d_model::Focus::Item(target) if target == id)
    );
}

#[test]
fn queued_effect_captures_its_view_translation_before_next_view_moves() {
    use tor_protocol::{EffectAppearance, EffectCue, EffectDelivery, EffectTiming};
    let event = Happening::Effect {
        caster: None,
        source: None,
        ability: None,
        tick: 3,
        timing: EffectTiming::Instant,
        presentation: tor_protocol::EffectPresentation::neutral(EffectAppearance::Bolt),
        object_model: None,
        delivery: EffectDelivery::Ray,
        cue: EffectCue::Neutral,
        segments: vec![
            vec![Position { x: -1, y: 2, z: 3 }],
            vec![Position { x: 5, y: 2, z: 3 }],
        ],
    };
    let queued = place_effect(event, IVec3::new(10, 20, 30));
    let Happening::Effect { segments, .. } = queued else {
        panic!("effect")
    };
    assert_eq!(
        segments,
        vec![
            vec![Position { x: 9, y: 22, z: 33 }],
            vec![Position {
                x: 15,
                y: 22,
                z: 33
            }]
        ]
    );
}

#[test]
fn ordered_spatial_outcomes_survive_unchanged_picture_revision_without_snapshot_replay() {
    use tor_protocol::{EffectAppearance, EffectCue, EffectDelivery, EffectTiming};
    let effect = |tick| Happening::Effect {
        caster: None,
        source: None,
        ability: None,
        tick,
        timing: EffectTiming::Instant,
        presentation: tor_protocol::EffectPresentation::neutral(EffectAppearance::Bolt),
        object_model: None,
        delivery: EffectDelivery::Ray,
        cue: EffectCue::Neutral,
        segments: vec![vec![Position { x: 2, y: 3, z: 0 }]],
    };
    let mut pending = presentation_events(&[effect(1)], IVec3::new(4, 0, 0));
    pending.extend(presentation_events(&[effect(2)], IVec3::new(4, 0, 0)));
    assert_eq!(
        pending.len(),
        2,
        "each accepted Outcome contributes once without a new picture"
    );
    for (event, tick) in pending.iter().zip([1, 2]) {
        assert!(
            matches!(event, Happening::Effect { tick: actual, segments, .. }
            if *actual == tick && segments[0][0] == Position { x: 6, y: 3, z: 0 })
        );
    }
    // Native model excludes spatial history from all snapshot/ordinary pictures.
    assert!(presentation_events(&[], IVec3::ZERO).is_empty());
}

#[derive(Resource, Default)]
struct PublicEffectsFixture(Vec<tor_protocol::PublicEffectView>);

#[test]
fn public_effect_snapshot_reuses_updates_and_removes_roots_without_local_expiry() {
    use tor_protocol::{
        EffectAnchor, EffectAppearance, EffectCue, EffectDelivery, PublicEffectView,
    };
    let mut app = App::new();
    let mut materials = Assets::<StandardMaterial>::default();
    let library = PropLibrary::new(props::PropMaterials::new(&mut materials));
    app.init_resource::<Game>()
        .init_resource::<Assets<Mesh>>()
        .insert_resource(materials)
        .insert_resource(library)
        .init_resource::<PublicEffectsFixture>()
        .add_systems(
            Update,
            |mut commands: Commands,
             mut game: ResMut<Game>,
             mut library: ResMut<PropLibrary>,
             mut meshes: ResMut<Assets<Mesh>>,
             fixture: Res<PublicEffectsFixture>| {
                reconcile_public_effects(
                    &mut commands,
                    &mut game,
                    &mut library,
                    &mut meshes,
                    &fixture.0,
                );
            },
        );
    let at = Position { x: 1, y: 2, z: 0 };
    let id = "b".repeat(40);
    let effect = PublicEffectView {
        id: id.clone(),
        observed_since: 10,
        expires_at: Some(20),
        presentation: tor_protocol::EffectPresentation::neutral(EffectAppearance::Cloud),
        cue: EffectCue::Fire,
        delivery: EffectDelivery::Area,
        segments: vec![vec![at]],
        anchors: vec![EffectAnchor {
            key: "a".repeat(40),
            position: at,
        }],
    };
    app.world_mut().resource_mut::<PublicEffectsFixture>().0 = vec![effect.clone()];
    app.update();
    let first = app.world().resource::<Game>().public_effects[&id].root;
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        app.world().resource::<Game>().public_effects[&id].root,
        first
    );
    assert_eq!(
        app.world_mut()
            .query::<&creatures::Fade>()
            .iter(app.world())
            .count(),
        0
    );
    assert_eq!(
        app.world_mut()
            .query::<&creatures::Bolt>()
            .iter(app.world())
            .count(),
        0
    );
    // Server-authored state updates the same logical instance; no duplicate roots.
    {
        let mut fixture = app.world_mut().resource_mut::<PublicEffectsFixture>();
        fixture.0[0].cue = EffectCue::Cold;
        fixture.0[0].segments[0][0].x = 2;
        fixture.0[0].anchors[0].position.x = 2;
        fixture.0[0].expires_at = None;
    }
    app.update();
    let second = app.world().resource::<Game>().public_effects[&id].root;
    assert_ne!(first, second);
    assert!(!app.world().entities().contains(first));
    assert_eq!(app.world().resource::<Game>().public_effects.len(), 1);
    app.world_mut()
        .resource_mut::<PublicEffectsFixture>()
        .0
        .clear();
    app.update();
    assert!(app.world().resource::<Game>().public_effects.is_empty());
    assert!(!app.world().entities().contains(second));
    // A newly attached snapshot can show an existing effect without a Start event.
    app.world_mut().resource_mut::<PublicEffectsFixture>().0 = vec![effect];
    app.update();
    assert_eq!(app.world().resource::<Game>().public_effects.len(), 1);
    let reattached = app.world().resource::<Game>().public_effects[&id].root;
    // Context replacement clears the previous observer's public-effect identities.
    use bevy::ecs::system::RunSystemOnce;
    app.world_mut()
        .run_system_once(|mut commands: Commands, mut game: ResMut<Game>| {
            let mut view = crate::test_support::view(1);
            view.context.epoch = 99;
            align(&mut commands, &mut game, &view);
        })
        .unwrap();
    assert!(app.world().resource::<Game>().public_effects.is_empty());
    assert!(!app.world().entities().contains(reattached));
}

#[test]
fn undropped_body_survives_its_first_half_second_of_fade() {
    let mut app = App::new();
    app.init_resource::<Game>()
        .init_resource::<Time>()
        .add_systems(Update, tend_the_dead);
    let entity = app.world_mut().spawn(Anim::corpse(1)).id();
    app.world_mut().resource_mut::<Game>().dying.push(DeadBody {
        id: ActorTarget::from_digest([4; 32]),
        entity,
        cell: IVec3::ZERO,
        appearance: creatures::BodyAppearance::new(CreatureModel::Placeholder, None, None),
        age: 2.5,
        holds: false,
        claimed: false,
    });
    app.update();
    assert!(
        app.world().entities().contains(entity),
        "an undropped body must fade, not vanish at the end of the fallen hold"
    );
}

#[test]
fn dramatic_death_is_not_removed_by_the_old_corpse_deadline() {
    use creatures::DeathMotion;
    let mut app = App::new();
    app.init_resource::<Game>()
        .init_resource::<Time>()
        .add_systems(Update, tend_the_dead);
    let mut spawn = |motion, holds| {
        let mut anim = Anim::new(1, Vec3::ZERO);
        anim.preview_death(motion);
        let entity = app.world_mut().spawn(anim).id();
        app.world_mut().resource_mut::<Game>().dying.push(DeadBody {
            id: ActorTarget::from_digest([4; 32]),
            entity,
            cell: IVec3::ZERO,
            appearance: creatures::BodyAppearance::new(CreatureModel::Placeholder, None, None),
            age: 2.05,
            holds,
            claimed: false,
        });
        entity
    };
    let ordinary = spawn(DeathMotion::Collapse, false);
    let dramatic = spawn(DeathMotion::Dramatic, false);
    let held = spawn(DeathMotion::Dramatic, true);
    app.update();
    let exists = |app: &App, e| app.world().entities().contains(e);
    assert!(exists(&app, ordinary));
    assert!(app
        .world()
        .get::<lighting::CorpseOpacity>(ordinary)
        .is_some());
    assert!(exists(&app, dramatic));
    assert!(app
        .world()
        .get::<lighting::CorpseOpacity>(dramatic)
        .is_none());
    for body in &mut app.world_mut().resource_mut::<Game>().dying {
        body.age = 7.0;
    }
    app.update();
    assert!(!exists(&app, dramatic));
    assert!(exists(&app, held), "a disclosed corpse still owns its body");
}

#[test]
fn a_dramatic_death_finishes_before_cleanup_at_normal_and_low_frame_rates() {
    use creatures::DeathMotion;
    for hz in [60, 15] {
        let mut app = app(CreatureModel::Placeholder);
        app.init_resource::<Time>();
        update(&mut app);
        let id = app.world().resource::<Fixture>().0.actors[0].id;
        let entity = app.world().resource::<Game>().actors[&id];
        assert!(app.world().get::<creatures::Rig>(entity).is_some());
        {
            let mut state = app.world_mut().get_mut::<Anim>(entity).unwrap();
            state.preview_death(DeathMotion::Dramatic);
            state.dead = Some(-0.35); // Preserve the actual corridor pre-roll.
        }
        app.world_mut().resource_mut::<Game>().dying.push(DeadBody {
            id,
            entity,
            cell: IVec3::ZERO,
            appearance: creatures::BodyAppearance::new(CreatureModel::Placeholder, None, None),
            age: 0.0,
            holds: false,
            claimed: false,
        });
        // The projection fixture has already put this actor in the view.
        // Drive just the two chained runtime systems after it starts dying.
        let mut schedule = Schedule::default();
        schedule.add_systems((creatures::animate, tend_the_dead).chain());
        let mut previous = -0.35;
        let mut expired = false;
        let mut starts = None;
        for frame in 0..hz * 9 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(1.0 / f64::from(hz)));
            schedule.run(app.world_mut());
            if let Some(anim) = app.world().get::<Anim>(entity) {
                previous = anim.dead.unwrap();
                if let Some(fade) = app.world().get::<lighting::CorpseOpacity>(entity) {
                    assert_eq!(previous, 1.0, "the corpse cannot fade while still falling");
                    assert!((0.0..1.0).contains(&fade.0));
                    starts.get_or_insert(frame);
                }
            } else {
                let first_fade = starts.expect("the body should visibly fade");
                // Dramatic linger is 3.18 seconds plus 0.60 seconds. The
                // displayed fall and fade must not stretch at low frame rates.
                let fade_start = (first_fade + 1) as f32 / hz as f32;
                assert!(
                    (fade_start - 3.78).abs() <= 1.0 / hz as f32,
                    "{hz} Hz fade started at {fade_start}s"
                );
                let frames = frame - first_fade;
                assert!((frames as f32 / hz as f32 - CORPSE_FADE_SECS).abs() < 0.11);
                assert_eq!(
                    previous, 1.0,
                    "cleanup at {hz} Hz erased the dramatic fall before it settled"
                );
                expired = true;
                break;
            }
        }
        assert!(expired, "unclaimed body never expired at {hz} Hz");
    }
}

#[test]
fn a_late_corpse_item_claim_stops_the_fade_and_removal_does_not_restart_it() {
    let mut app = App::new();
    app.init_resource::<Game>()
        .init_resource::<Time>()
        .add_systems(Update, tend_the_dead);
    let entity = app.world_mut().spawn(Anim::corpse(1)).id();
    app.world_mut().resource_mut::<Game>().dying.push(DeadBody {
        id: ActorTarget::from_digest([4; 32]),
        entity,
        cell: IVec3::ZERO,
        appearance: creatures::BodyAppearance::new(CreatureModel::Placeholder, None, None),
        age: 2.5,
        holds: false,
        claimed: false,
    });
    app.update();
    let fade = |app: &App| {
        app.world()
            .get::<lighting::CorpseOpacity>(entity)
            .map(|o| o.0)
    };
    assert!((fade(&app).unwrap() - 0.8).abs() < 1e-5);
    app.world_mut().resource_mut::<Game>().dying[0].holds = true;
    app.update();
    assert!(fade(&app).is_none());
    assert!(app.world().entities().contains(entity));
    app.world_mut().resource_mut::<Game>().dying[0].holds = false;
    app.update();
    assert!(!app.world().entities().contains(entity));
}

#[test]
fn current_stairs_keep_their_recipe_in_darkness_then_use_only_map_memory() {
    use bevy::mesh::VertexAttributeValues;
    use lighting::Appearance;
    use tor_protocol::RememberedMapCell;

    let mut app = app(CreatureModel::Placeholder);
    app.add_systems(
        Update,
        (project_terrain, lighting::shade, lighting::lamps)
            .chain()
            .after(project),
    );
    let at = Position { x: 2, y: 0, z: 0 };
    let mut stair = app.world().resource::<Fixture>().0.visible[0].clone();
    stair.position = at;
    stair.key = "review-stair".into();
    stair.stairs_down = true;
    app.world_mut()
        .resource_mut::<Fixture>()
        .0
        .visible
        .push(stair.clone());
    update(&mut app);
    let current = app.world().resource::<Game>().cells[&ivec(at)].0;
    assert_eq!(
        app.world().get::<Appearance>(current),
        Some(&Appearance::Lit)
    );

    let tick = |app: &App| {
        app.world()
            .entity(current)
            .get_ref::<Appearance>()
            .unwrap()
            .last_changed()
    };
    let original = tick(&app);
    update(&mut app);
    assert_eq!(
        tick(&app),
        original,
        "unchanged stairs must not invalidate scene lighting"
    );
    app.world_mut().resource_mut::<Fixture>().0.visible[1].lit = false;
    update(&mut app);
    assert_ne!(tick(&app), original);
    assert_eq!(app.world().resource::<Game>().cells[&ivec(at)].0, current);
    assert_eq!(
        app.world().get::<Appearance>(current),
        Some(&Appearance::Unlit)
    );
    assert_eq!(
        app.world().resource::<Game>().cave.open[&bevy_cell(ivec(at))],
        Appearance::Unlit
    );

    {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        fixture.0.visible.pop();
        fixture.0.memory.push(RememberedMapCell {
            object_presentation: None,
            key: stair.key.clone(),
            position: at,
            wall: false,
            material: String::new(),
            asset: None,
            place_hint: false,
            stairs_up: false,
            stairs_down: true,
            trap: None,
            door: None,
            ground_items: vec![],
        });
    }
    update(&mut app);
    let world = app.world();
    let game = world.resource::<Game>();
    let (remembered, look, _) = game.cells[&ivec(at)];
    assert!(matches!(look, CellLook::StairsDown(_)));
    assert!(!world.entities().contains(current));
    assert_eq!(
        world.get::<Appearance>(remembered),
        Some(&Appearance::Remembered)
    );
    assert_eq!(game.cave.open[&bevy_cell(ivec(at))], Appearance::Remembered);
    let mut rendered_parts = 0;
    for child in world.get::<Children>(remembered).unwrap().iter() {
        if let Some(mesh) = world.get::<Mesh3d>(child) {
            let meshes = world.resource::<Assets<Mesh>>();
            let Some(VertexAttributeValues::Float32x4(colors)) = meshes
                .get(&mesh.0)
                .unwrap()
                .attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("remembered stairs have gray vertex pigments");
            };
            assert!(colors.iter().all(|[r, g, b, _]| r == g && r == b));
            rendered_parts += 1;
        }
        if let Some(lamp) = world.get::<PointLight>(child) {
            assert_eq!(lamp.intensity, 0.0);
        }
    }
    assert!(rendered_parts > 0);
    let never_seen = bevy_cell(ivec(Position { x: 3, ..at }));
    assert!(!game.cave.open.contains_key(&never_seen));
    assert!(!game.cave.solids.contains_key(&never_seen));
}

#[test]
fn a_disclosed_actor_without_terrain_does_not_reveal_or_light_a_tile() {
    let mut app = app(CreatureModel::Placeholder);
    app.add_systems(Update, project_terrain.after(project));
    let (at, actor_id) = {
        let mut fixture = app.world_mut().resource_mut::<Fixture>();
        let at = Position { x: 3, y: 2, z: 0 };
        fixture.0.actors[0].position = at;
        (at, fixture.0.actors[0].id)
    };
    update(&mut app);
    let world = app.world();
    let game = world.resource::<Game>();
    let actor = game.actors[&actor_id];
    assert_eq!(
        world.get::<lighting::Appearance>(actor),
        Some(&lighting::Appearance::Unlit)
    );
    assert!(!game.cave.open.contains_key(&bevy_cell(ivec(at))));
    assert!(!game.cave.solids.contains_key(&bevy_cell(ivec(at))));
}

#[test]
fn server_awareness_keeps_the_creature_and_disclosed_neighbor_cells_current_in_darkness() {
    use crate::local_host::{new_game, ScenarioChoice};
    use crate::net::{Event, Network};
    use lighting::Appearance;
    use std::{
        fs,
        path::Path,
        time::{Duration, Instant},
    };

    // Start authoritative standalone servers on the same authored chamber.
    // The only difference is region illumination. Nothing in this fixture
    // calculates the radius or writes CellView rows on the client.
    let root = crate::launch::repo_root()
        .join(".local/3d-awareness")
        .join(uuid::Uuid::new_v4().to_string());
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/menagerie");
    // The wire chart is anchored on the owner's body, not the region origin.
    let at = |x, y| Position {
        x: x - 2,
        y: y - 4,
        z: 0,
    };
    let subject = at(4, 4);
    let loot = at(5, 4);
    let edge = at(6, 4);
    let beyond = at(7, 4);
    let occluded = at(2, 6);
    let neighbors = [subject, at(3, 4), loot, at(4, 3), at(4, 5), edge];
    for lit in [true, false] {
        let package = root.join(if lit { "lit" } else { "dark" });
        fs::create_dir_all(package.join("regions")).unwrap();
        fs::create_dir_all(package.join("catalog")).unwrap();
        for name in [
            "scenario.toml",
            "rules.toml",
            "catalog/actors.toml",
            "catalog/items.toml",
        ] {
            fs::copy(source.join(name), package.join(name)).unwrap();
        }
        let species = fs::read_to_string(source.join("catalog/creatures.toml")).unwrap();
        let (header, remaining) = species
            .split_once("[creatures.species.\"rogue.emu\"]")
            .unwrap();
        assert!(header.contains("awareness = 1"));
        fs::write(
            package.join("catalog/creatures.toml"),
            format!(
                "{}[creatures.species.\"rogue.emu\"]{remaining}",
                header.replacen("awareness = 1", "awareness = 3", 1)
            ),
        )
        .unwrap();
        fs::write(
            package.join("regions/1.toml"),
            format!(r#"
id = 1
name = "Awareness review chamber"
size = [12, 9, 2]
chamber = true
gravity = [0, 0, -1]
lit = {lit}
anchors = {{ start = [2, 4, 0] }}
walls = [[2, 5, 0], [2, 5, 1]]
actors = [{{ id = 2, at = [4, 4, 0], archetype = "rogue.hobgoblin", controller = "ai", ai = "wander" }}]
items = [
  {{ id = 101, at = [5, 4, 0], archetype = "rogue.ration" }},
  {{ id = 102, at = [7, 4, 0], archetype = "rogue.clean_bandage" }}
]
"#),
        ).unwrap();
        tor_server::scenario_package::validate(&package).expect("valid local scenario");
        let started = new_game(
            &ScenarioChoice {
                id: "menagerie".into(),
                version: "1.0".into(),
                path: package,
            },
            42,
            &root.join(if lit { "lit-saves" } else { "dark-saves" }),
        )
        .unwrap();
        let mut network = Network::start(started.host.address(), started.token, ActorId(1), false);
        let deadline = Instant::now() + Duration::from_secs(20);
        let view = 'receive: loop {
            for event in network.frame_events() {
                match event {
                    Event::View(view) if view.has_control && !view.visible.is_empty() => {
                        break 'receive *view
                    }
                    Event::Fatal(error) => panic!("{error}"),
                    _ => {}
                }
            }
            assert!(
                Instant::now() < deadline,
                "no controlled observation received"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        network.shutdown().unwrap();
        started.host.shutdown().unwrap();
        assert_eq!(view.feet, at(2, 4));
        for position in neighbors {
            assert!(
                view.visible
                    .iter()
                    .any(|cell| cell.position == position && !cell.wall && cell.lit == lit),
                "server did not disclose {position:?}, lit={lit}"
            );
        }
        let sensed = view
            .actors
            .iter()
            .find(|actor| !actor.is_self && actor.position == subject)
            .expect("server disclosed the creature");
        let sensed_id = sensed.id;
        let item = view
            .items
            .iter()
            .find(|item| item.position == loot)
            .expect("the server disclosed the item beside the creature")
            .id;
        assert_eq!(view.items.iter().any(|item| item.position == beyond), lit);
        assert_eq!(view.visible.iter().any(|cell| cell.position == beyond), lit);
        assert!(
            !view.visible.iter().any(|cell| cell.position == occluded),
            "a wall still blocks discovery"
        );

        let mut client = app(CreatureModel::Placeholder);
        client.world_mut().resource_mut::<Fixture>().0 = view;
        client.add_systems(Update, project_terrain.after(project));
        update(&mut client);
        let world = client.world();
        let game = world.resource::<Game>();
        let cell_at = |position| bevy_cell(ivec(position) + game.offset);
        let want = if lit {
            Appearance::Lit
        } else {
            Appearance::Unlit
        };
        for position in neighbors {
            assert_eq!(game.cave.open.get(&cell_at(position)), Some(&want));
        }
        assert_eq!(
            world.get::<Appearance>(game.actors[&sensed_id]),
            Some(&want)
        );
        let item_entity = game
            .items
            .iter()
            .find(|entity| {
                matches!(
                    world.get::<crate::picking::Pick>(**entity),
                    Some(crate::picking::Pick(tor_client_3d_model::Focus::Item(id))) if *id == item
                )
            })
            .expect("the disclosed item has a rendered presentation");
        assert_eq!(world.get::<Appearance>(*item_entity), Some(&want));
        assert_eq!(game.cave.open.contains_key(&cell_at(beyond)), lit);
        assert!(!game.cave.open.contains_key(&cell_at(occluded)));
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn haunted_chapel_ghost_uses_the_same_disclosed_body_on_both_planes() {
    use std::sync::Arc;
    use tor_client_common::{ClientState, Palette};
    use tor_protocol::{
        Action, ActorId, Direction, HistoryPage, PaletteBody, PaletteUpdate, Readiness, Snapshot,
        StreamContext, StreamCursor, StreamId,
    };
    use tor_server::{
        journal::Command,
        scenario_package,
        wire_adapter::{decode_command, DecodedCommand, DisplayCommand},
        Engine, Failure,
    };

    let path = crate::launch::repo_root().join("scenarios/haunted-chapel");
    let scenario = scenario_package::load(&path, 7, None, false).unwrap();
    let mut engine = Engine::memory(scenario).unwrap();
    let pilgrim = ActorId(1);
    let asset = "creature.undead.incorporeal.ghost.chapel";
    let project = |engine: &Engine| {
        let state = engine.state(pilgrim).unwrap();
        let mut palette = Palette::default();
        palette.apply(&PaletteUpdate {
            revision: 1,
            body: PaletteBody::Full {
                assets: engine.palette(pilgrim).unwrap().into_iter().collect(),
            },
        });
        let snapshot = Snapshot {
            context: StreamContext {
                stream: StreamId("chapel-review".into()),
                epoch: 0,
            },
            readiness: Readiness {
                revision: 0,
                admission: false,
                resume: vec![],
                cancel: vec![],
            },
            intentions: vec![],
            travel: None,
            actor: pilgrim,
            branch: engine.branch().clone(),
            cursor: StreamCursor {
                sequence: 0,
                tick: state.observation.tick,
            },
            state: Arc::new(state),
            has_control: true,
            history: HistoryPage {
                entries: vec![],
                older_before: None,
            },
        };
        let client = ClientState::from_snapshot(snapshot).unwrap();
        tor_client_3d_model::view(&client, &palette)
    };
    let submit = |engine: &mut Engine, command: Command| {
        let branch = engine.branch().clone();
        engine.command(
            "player",
            "3d-chapel-test",
            pilgrim,
            &uuid::Uuid::new_v4().to_string(),
            &branch,
            command,
        )
    };
    let ready = |engine: &mut Engine| -> Result<(), Failure> {
        for _ in 0..64 {
            let Some(who) = engine.next_actor().filter(|who| engine.is_ai(*who)) else {
                break;
            };
            engine.advance_ai(who)?;
        }
        assert_eq!(engine.next_actor(), Some(pilgrim));
        Ok(())
    };
    let act = |engine: &mut Engine, action: Action| -> Result<(), Failure> {
        ready(engine)?;
        let action = engine.decode_action(pilgrim, &action)?;
        let expected_boundary = engine.causal_boundary(pilgrim)?;
        submit(
            engine,
            Command::Act {
                expected_boundary,
                action,
            },
        )?;
        Ok(())
    };

    assert!(project(&engine).actors.iter().all(|actor| actor.is_self));
    for _ in 0..3 {
        act(
            &mut engine,
            Action::Move {
                direction: Direction::East,
            },
        )
        .unwrap();
    }
    assert_eq!(engine.palette_region(pilgrim), Some(2));
    let material = (0..40)
        .find_map(|_| {
            let observation = engine.observation(pilgrim).unwrap();
            assert_eq!(
                observation.plane.unwrap().plane.description,
                "the material world"
            );
            if let Some(ghost) = observation
                .visible_actors
                .iter()
                .find(|row| row.asset.as_deref() == Some(asset))
            {
                return Some(
                    project(&engine)
                        .actors
                        .into_iter()
                        .find(|actor| actor.id == ghost.id)
                        .expect("glimpse projects into the scene"),
                );
            }
            act(&mut engine, Action::Wait).unwrap();
            None
        })
        .expect("seed 7 gives at least one material glimpse");
    assert_eq!(material.model, CreatureModel::Ghost);
    assert!(material.appearance_seed.is_some());
    assert!(material.hostile, "a glimpsed ghost is a hostile target");
    assert!(matches!(
        tor_client_3d_model::attack_at_hand(&project(&engine), material.id),
        Some(tor_client_3d_model::Cmd::Attack(id)) if id == material.id
    ));

    // Put the chapel's real potion in hand without routing through the
    // vestry; ordinary drinking still drives the authored plane shift.
    engine.enable_wizard().unwrap();
    let DecodedCommand::Display {
        operation: DisplayCommand::Wizard { operation },
        ..
    } = decode_command(&tor_protocol::Command::Wizard {
        expected_revision: 0,
        operation: "item give self identity item.potion.veil-incense".into(),
    })
    .unwrap()
    else {
        panic!("expected chapel potion wizard command");
    };
    let expected_boundary = engine.causal_boundary(pilgrim).unwrap();
    submit(
        &mut engine,
        Command::Wizard {
            display_basis: None,
            expected_boundary,
            operation,
        },
    )
    .unwrap();
    ready(&mut engine).unwrap();
    let incense = engine
        .observation(pilgrim)
        .unwrap()
        .inventory
        .into_iter()
        .find(|item| item.class == tor_protocol::ItemClass::Potion)
        .unwrap();
    // Finite-item work goes through the same admission step as a wire Act.
    let drink = engine
        .decode_action(pilgrim, &Action::Drink { item: incense.id })
        .unwrap();
    let expected_boundary = engine.causal_boundary(pilgrim).unwrap();
    submit(
        &mut engine,
        Command::AdmitIntention {
            expected_boundary,
            action: drink,
        },
    )
    .unwrap();
    assert!(engine.execute_next_intention().unwrap().is_some());
    for _ in 0..8 {
        if engine.palette_region(pilgrim) == Some(1002) {
            break;
        }
        act(&mut engine, Action::Wait).unwrap();
    }
    assert_eq!(engine.palette_region(pilgrim), Some(1002));
    let ethereal = project(&engine)
        .actors
        .into_iter()
        .find(|actor| actor.id == material.id)
        .expect("the same ghost is now directly seen");
    assert_eq!(ethereal.model, CreatureModel::SolidGhost);
    assert_eq!(ethereal.appearance_seed, material.appearance_seed);
}

#[test]
fn basic_melee_uses_a_ghost_touch_only_with_no_disclosed_weapon() {
    for (model, armed, expected) in [
        (CreatureModel::Ghost, false, Move::SpectralTouch),
        (CreatureModel::SolidGhost, false, Move::SpectralTouch),
        (CreatureModel::Ghost, true, Move::Strike),
        (CreatureModel::Human, false, Move::Strike),
    ] {
        let mut app = app(model);
        app.add_systems(Update, react.after(creatures::loading::poll));
        let caster = {
            let mut fixture = app.world_mut().resource_mut::<Fixture>();
            let actor = &mut fixture.0.actors[0];
            if armed {
                actor.wearing.weapons[0] = Some(tor_client_3d_model::ItemModel::ShortSword);
            }
            actor.id
        };
        update(&mut app);
        app.world_mut()
            .resource_mut::<Fixture>()
            .0
            .events
            .push(Happening::Ability {
                caster: Some(caster),
                target: None,
                id: "basic_melee".into(),
                name: "display text is not a cue".into(),
                outcome: tor_protocol::AbilityOutcome::Applied,
                strike: None,
            });
        app.update();
        let world = app.world();
        let entity = world.resource::<Game>().actors[&caster];
        assert_eq!(
            world
                .get::<Anim>(entity)
                .unwrap()
                .action
                .map(|(action, _)| action),
            Some(expected)
        );
    }
}

#[test]
fn dungeon_flight_tracks_a_cached_body_without_a_refit() {
    let mut app = app(CreatureModel::Fairy);
    update(&mut app);
    let id = app.world().resource::<Fixture>().0.actors[0].id;
    let entity = app.world().resource::<Game>().actors[&id];
    for flying in [true, false] {
        app.world_mut().resource_mut::<Fixture>().0.actors[0].airborne = flying;
        update(&mut app);
        assert_eq!(app.world().get::<Anim>(entity).unwrap().airborne, flying);
    }
}
