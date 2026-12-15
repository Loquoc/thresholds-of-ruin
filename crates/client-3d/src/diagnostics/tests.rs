use super::*;
use bevy::{
    asset::RenderAssetUsages,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    time::TimeUpdateStrategy,
};
use std::time::Duration;

struct Fixture {
    app: App,
    directory: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!("tor-capture-{}", uuid::Uuid::new_v4()));
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<AppExit>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1)))
            .insert_resource(Diagnostics {
                capture: Some(directory.clone()),
                capture_every: Some(0.4),
                ..default()
            })
            .add_systems(Update, capture);
        app.world_mut()
            .resource_mut::<Time<Virtual>>()
            .set_max_delta(Duration::from_secs(1));
        Self { app, directory }
    }

    fn screenshots(&mut self) -> Vec<Entity> {
        self.app
            .world_mut()
            .query_filtered::<Entity, With<Screenshot>>()
            .iter(self.app.world())
            .collect()
    }

    fn request_first(&mut self) -> Entity {
        for _ in 0..8 {
            self.app.update();
            if let Some(entity) = self.screenshots().first() {
                return *entity;
            }
        }
        panic!("The fixture must reach an actual screenshot request");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.directory.exists() {
            std::fs::remove_dir_all(&self.directory).unwrap();
        }
    }
}

#[test]
fn stalled_gpu_readback_keeps_only_one_screenshot_request() {
    let mut fixture = Fixture::new();
    let first = fixture.request_first();
    // Without a renderer, the genuine screenshot entity remains pending.
    // Keep driving the real capture system past many scheduled intervals.
    for _ in 0..64 {
        fixture.app.update();
    }
    assert_eq!(fixture.screenshots(), vec![first]);
    let diagnostics = fixture.app.world().resource::<Diagnostics>();
    assert_eq!(diagnostics.pending_shots, 1);
    assert_eq!(diagnostics.shots, 1);
}

#[test]
fn completed_readback_saves_the_image_and_allows_the_next_capture() {
    let mut fixture = Fixture::new();
    let first = fixture.request_first();
    let image = Image::new_fill(
        Extent3d {
            width: 8,
            height: 8,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[96, 128, 160, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD,
    );
    fixture.app.world_mut().trigger(ScreenshotCaptured {
        entity: first,
        image,
    });
    fixture.app.world_mut().entity_mut(first).despawn();
    assert_eq!(
        fixture.app.world().resource::<Diagnostics>().pending_shots,
        0
    );
    let png = std::fs::read(fixture.directory.join("shot-01.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    for _ in 0..64 {
        fixture.app.update();
    }
    assert_eq!(fixture.screenshots().len(), 1);
    let diagnostics = fixture.app.world().resource::<Diagnostics>();
    assert_eq!(diagnostics.shots, 2);
    assert_eq!(diagnostics.pending_shots, 1);
    assert!(!diagnostics.capture_failed);
}

#[test]
fn stalled_readback_still_reaches_the_existing_failure_deadline() {
    let mut fixture = Fixture::new();
    fixture.request_first();
    let limit = fixture.app.world().resource::<Time<Real>>().elapsed_secs() + 1.0;
    fixture
        .app
        .world_mut()
        .resource_mut::<Diagnostics>()
        .quit_after = Some(limit);
    for _ in 0..16 {
        fixture.app.update();
    }
    assert!(fixture
        .app
        .world_mut()
        .resource_mut::<Messages<AppExit>>()
        .drain()
        .any(|event| event.is_error()));
    assert_eq!(fixture.screenshots().len(), 1);
}

#[test]
fn wall_clock_capture_delay_is_independent_of_animation_clamping() {
    let mut fixture = Fixture::new();
    fixture
        .app
        .world_mut()
        .resource_mut::<Time<Virtual>>()
        .set_max_delta(Duration::from_millis(250));
    fixture
        .app
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(5)));
    fixture.app.update();
    fixture.app.update();
    assert!(fixture.app.world().resource::<Time<Real>>().elapsed_secs() >= 5.0);
    assert!(
        fixture
            .app
            .world()
            .resource::<Time<Virtual>>()
            .elapsed_secs()
            < 3.0
    );
    assert_eq!(fixture.screenshots().len(), 1);
}

#[test]
fn wall_clock_quit_deadline_is_independent_of_animation_clamping() {
    let mut fixture = Fixture::new();
    fixture
        .app
        .world_mut()
        .resource_mut::<Time<Virtual>>()
        .set_max_delta(Duration::from_millis(250));
    fixture
        .app
        .world_mut()
        .resource_mut::<Diagnostics>()
        .quit_after = Some(1.0);
    fixture
        .app
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(5)));
    fixture.app.update();
    fixture.app.update();
    assert!(fixture
        .app
        .world_mut()
        .resource_mut::<Messages<AppExit>>()
        .drain()
        .any(|event| event.is_success()));
    assert!(fixture.screenshots().is_empty());
}

#[test]
fn only_a_matching_visible_installed_corpse_counts_as_render_evidence() {
    use bevy::ecs::system::{RunSystemOnce, SystemState};
    use tor_client_3d_model::{Focus, GroundItem, ItemSurface};

    let mut world = World::new();
    let mut materials = Assets::<StandardMaterial>::default();
    world.insert_resource(PropLibrary::new(PropMaterials::new(&mut materials)));
    world.init_resource::<Assets<Mesh>>();
    let (ready, pending) = world
        .run_system_once(
            |mut commands: Commands,
             mut library: ResMut<PropLibrary>,
             mut meshes: ResMut<Assets<Mesh>>| {
                let ready = creatures::corpse::spawn_corpse(
                    &mut commands,
                    &mut library,
                    &mut meshes,
                    CreatureModel::Equine,
                    Vec3::X,
                    0.0,
                    7,
                );
                let pending = creatures::corpse::request_corpse(
                    &mut commands,
                    &mut library,
                    &mut meshes,
                    creatures::BodyAppearance::new(CreatureModel::Equine, None, None),
                    Vec3::X,
                    0.0,
                );
                (ready, pending)
            },
        )
        .unwrap();
    for entity in [ready, pending] {
        world.entity_mut(entity).insert((
            InheritedVisibility::VISIBLE,
            GlobalTransform::from_translation(Vec3::X),
        ));
    }
    assert!(world.get::<ActorBody>(ready).is_none());
    assert!(
        world.get::<creatures::Rig>(pending).is_some(),
        "pending stand-in has a rig"
    );
    let id = tor_protocol::ItemTarget::from_digest([27; 32]);
    let seed = Some(tor_protocol::AppearanceSeed::from_digest([19; 32]));
    let appearance = creatures::BodyAppearance::new(CreatureModel::Equine, seed, None);
    let mut game = Game::default();
    game.corpses.insert(
        id,
        CachedCorpse {
            entity: ready,
            cell: IVec3::X,
            appearance,
        },
    );
    let mut view = crate::test_support::view(0);
    view.items.push(GroundItem {
        id,
        model: ItemModel::Corpse,
        surface: ItemSurface::Neutral,
        corpse_model: CreatureModel::Equine,
        corpse_seed: seed,
        corpse_gender: None,
        name: "equine corpse".into(),
        class: tor_protocol::ItemClass::Corpse,
        quantity: 1,
        description: String::new(),
        position: Position { x: 1, y: 0, z: 0 },
        reachable: true,
    });
    let mut state = SystemState::<RetainedCorpseEvidence>::new(&mut world);
    let center = |point: Vec3| (point.x == 1.0).then_some([0.5, 0.5]);
    let rows = state.get(&world).unwrap().collect(&game, &view, center);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["target"], serde_json::json!(id));
    assert_eq!(rows[0]["source"], "fresh_corpse");
    assert_eq!(rows[0]["render_entity"], serde_json::json!(ready.to_bits()));
    assert_eq!(rows[0]["presented_plan"], "Quadruped");
    assert_eq!(rows[0]["presented_biped_body"], serde_json::Value::Null);
    assert!(state
        .get(&world)
        .unwrap()
        .collect(&game, &view, |_| Some([2., 0.5]))
        .is_empty());

    game.corpses.get_mut(&id).unwrap().entity = pending;
    assert!(state
        .get(&world)
        .unwrap()
        .collect(&game, &view, center)
        .is_empty());
    // Failure may leave the stand-in, but it must not qualify as installed.
    world
        .entity_mut(pending)
        .remove::<creatures::loading::PendingModel>()
        .insert(creatures::loading::LoadFailed);
    assert!(state
        .get(&world)
        .unwrap()
        .collect(&game, &view, center)
        .is_empty());
    game.corpses.get_mut(&id).unwrap().entity = ready;
    view.items[0].position.x = 2;
    assert!(state
        .get(&world)
        .unwrap()
        .collect(&game, &view, center)
        .is_empty());
    view.items[0].position.x = 1;
    view.items[0].corpse_gender = Some(tor_protocol::AppearanceGender::Female);
    assert!(state
        .get(&world)
        .unwrap()
        .collect(&game, &view, center)
        .is_empty());
    view.items[0].corpse_gender = None;
    assert!(state
        .get(&world)
        .unwrap()
        .collect(&game, &crate::test_support::view(0), center)
        .is_empty());
    let cached = game.corpses.remove(&id).unwrap();
    let actor = ActorTarget::from_digest([31; 32]);
    game.dying.push(DeadBody {
        id: actor,
        entity: ready,
        cell: IVec3::X,
        appearance,
        age: 0.,
        holds: true,
        claimed: true,
    });
    // A matching, held body is not evidence without its actual item pick.
    assert!(state
        .get(&world)
        .unwrap()
        .collect(&game, &view, center)
        .is_empty());
    let wrong = tor_protocol::ItemTarget::from_digest([28; 32]);
    world
        .entity_mut(ready)
        .insert(crate::picking::Pick(Focus::Item(wrong)));
    assert!(state
        .get(&world)
        .unwrap()
        .collect(&game, &view, center)
        .is_empty());
    world
        .entity_mut(ready)
        .insert(crate::picking::Pick(Focus::Item(id)));
    let rows = state.get(&world).unwrap().collect(&game, &view, center);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["target"], serde_json::json!(id));
    assert_eq!(rows[0]["source"], "fallen_actor");
    assert_eq!(rows[0]["actor"], serde_json::json!(actor));
    assert_eq!(rows[0]["render_entity"], serde_json::json!(ready.to_bits()));
    assert_eq!(rows[0]["presented_plan"], "Quadruped");
    game.dying[0].holds = false;
    assert!(state
        .get(&world)
        .unwrap()
        .collect(&game, &view, center)
        .is_empty());
    game.dying.clear();
    game.corpses.insert(id, cached);
    world.entity_mut(ready).insert(InheritedVisibility::HIDDEN);
    assert!(state
        .get(&world)
        .unwrap()
        .collect(&game, &view, center)
        .is_empty());
    world
        .entity_mut(ready)
        .insert(InheritedVisibility::VISIBLE)
        .remove::<creatures::Rig>();
    assert!(state
        .get(&world)
        .unwrap()
        .collect(&game, &view, center)
        .is_empty());
}

#[test]
fn capture_reports_proportions_from_the_installed_rig() {
    use bevy::ecs::system::RunSystemOnce;

    let mut world = World::new();
    let mut materials = Assets::<StandardMaterial>::default();
    world.insert_resource(PropLibrary::new(PropMaterials::new(&mut materials)));
    world.init_resource::<Assets<Mesh>>();
    let (masculine, feminine) = world
        .run_system_once(
            |mut commands: Commands,
             mut library: ResMut<PropLibrary>,
             mut meshes: ResMut<Assets<Mesh>>| {
                let mut build = |woman| {
                    let look =
                        creatures::Look::preview_adjusted(CreatureModel::Human, 7, |variant| {
                            variant.woman = woman;
                            variant.beard = false;
                        });
                    let root = commands.spawn(Transform::default()).id();
                    let rig =
                        creatures::spawn(&mut commands, &mut library, &mut meshes, root, &look);
                    (rig.plan, rig.biped_body_diagnostics())
                };
                (build(false), build(true))
            },
        )
        .unwrap();
    assert_eq!(masculine, (creatures::Plan::Biped, Some("masculine")));
    assert_eq!(feminine, (creatures::Plan::Biped, Some("feminine")));
}
