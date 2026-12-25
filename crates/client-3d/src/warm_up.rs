//! Draws one of everything before the player can see it.
//!
//! A pipeline compiles on the frame that first needs it, and that frame waits.
//! Compiling every material the dungeon uses takes seconds, so it happens
//! behind the title screen or, when a game starts directly, behind the splash.
use crate::cave::CaveSurface;
use crate::lighting::Appearance;
use crate::startup::Presented;
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

/// Drawn only to have its pipelines ready. Anything without a light state is
/// undisclosed and wears a flat silhouette, whose shaders are not the game's.
#[derive(Component)]
#[require(Appearance = Appearance::Lit)]
pub(crate) struct WarmUp;

#[derive(Component)]
struct PackedCopy;

/// Rendered frames after which everything spawned here has been drawn,
/// packed copies included.
const FRAMES: u64 = 3;

/// A shader that never compiles must not hold the menu forever.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);

/// Pipelines the renderer has asked for and other threads still compile, as
/// of its last finished frame.
#[derive(Resource, Clone, Default)]
struct Compiling(Arc<AtomicUsize>);

fn count_compiling(
    cache: Res<bevy::render::render_resource::PipelineCache>,
    compiling: Res<Compiling>,
) {
    let waiting = cache.waiting_pipelines().count();
    compiling.0.store(waiting, Ordering::Release);
}

pub(crate) struct WarmUpPlugin;

impl Plugin for WarmUpPlugin {
    fn build(&self, app: &mut App) {
        use bevy::render::{Render, RenderApp, RenderSystems};
        let compiling = Compiling::default();
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            // Before the frame is counted, so a counted frame is up to date.
            render.insert_resource(compiling.clone()).add_systems(
                Render,
                count_compiling
                    .after(RenderSystems::Render)
                    .before(RenderSystems::Cleanup),
            );
        }
        app.insert_resource(compiling)
            .init_resource::<Progress>()
            // The renderer takes a mesh's vertices on the frame it is added,
            // so packed copies are made at once. Props also take their game
            // materials in this frame, or the first draw would compile the
            // plain ones they never wear in play.
            .add_systems(
                Update,
                (advance, pack)
                    .chain()
                    .before(crate::scene::receive)
                    .before(crate::surface::upgrade_model_materials),
            );
    }
}

#[derive(Resource, Default)]
pub(crate) enum Progress {
    #[default]
    Waiting,
    /// The next swatch layout to draw, and the frame of the last thing drawn.
    Drawing(usize, u64),
    Done,
}

impl Progress {
    pub(crate) fn done(&self) -> bool {
        matches!(self, Self::Done)
    }
}

/// Holds the first scene back while warm-ups draw.
pub(crate) fn finished(progress: Option<Res<Progress>>) -> bool {
    progress.is_none_or(|progress| progress.done())
}

#[allow(clippy::too_many_arguments)]
fn advance(
    mut commands: Commands,
    mut progress: ResMut<Progress>,
    session: Option<Res<crate::session::Session>>,
    frames: Res<Presented>,
    palette: Option<Res<crate::Palette>>,
    library: Option<ResMut<crate::props::PropLibrary>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut caves: ResMut<Assets<crate::cave::CaveMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    warm: Query<Entity, With<WarmUp>>,
    compiling: Res<Compiling>,
    clock: Res<Time<Real>>,
    mut began: Local<Option<std::time::Duration>>,
) {
    let frame = frames.count();
    match *progress {
        Progress::Waiting => {
            // A direct launch waits for a camera frame, as its scene does.
            let up = session.map_or(frame > 0, |session| session.title_is_up(frame));
            if let (true, Some(palette), Some(mut library)) = (up, palette, library) {
                spawn_terrain(&mut commands, &palette, &mut meshes, &mut caves);
                spawn_models(&mut commands, &mut library, &mut meshes);
                spawn_lamp(&mut commands);
                *progress = Progress::Drawing(0, frame);
            }
        }
        // One layout to a frame, so the title screen keeps moving meanwhile.
        Progress::Drawing(next, since) if next < LAYOUTS => {
            if let (true, Some(library)) = (frame > since, library) {
                spawn_swatch(&mut commands, next, &library, &mut meshes, &mut materials);
                *progress = Progress::Drawing(next + 1, frame);
            }
        }
        Progress::Drawing(_, since) if frame >= since + FRAMES => {
            let waited = clock.elapsed() - *began.get_or_insert(clock.elapsed());
            if compiling.0.load(Ordering::Acquire) > 0 && waited < PATIENCE {
                return;
            }
            if crate::props::profile_builds() {
                eprintln!("3d_warm_up_done waited_ms={}", waited.as_millis());
            }
            for entity in &warm {
                commands.entity(entity).despawn();
            }
            *progress = Progress::Done;
        }
        _ => {}
    }
}

/// Materials the dungeon draws with, shown once behind the title so their
/// shaders are ready before the first world is.
fn spawn_terrain(
    commands: &mut Commands,
    palette: &crate::Palette,
    meshes: &mut Assets<Mesh>,
    caves: &mut Assets<crate::cave::CaveMaterial>,
) {
    let live = palette.atlas.is_none();
    spawn_rock(commands, &palette.cave_mat, live, meshes, caves);
    for (index, material) in palette.crystal_mat.iter().enumerate() {
        commands.spawn((
            WarmUp,
            Mesh3d(meshes.add(Sphere::new(0.3))),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(0.6 + index as f32 * 0.7, 0.5, 0.0),
        ));
    }
}

fn spawn_rock(
    commands: &mut Commands,
    natural: &Handle<crate::cave::CaveMaterial>,
    live: bool,
    meshes: &mut Assets<Mesh>,
    caves: &mut Assets<crate::cave::CaveMaterial>,
) {
    use crate::scene::plane_echoes::{seen_through, Unshadowed};
    // A pipeline belongs to a vertex layout, so only real rock will do. Natural
    // rock has a shader of its own; every built surface shares the other.
    let built = CaveSurface::Limestone;
    let built = caves.add(crate::terrain_material(
        built.cave_params(),
        built.roughness(),
    ));
    // The other plane shows through as blended rock, which is never painted.
    let echoes: Vec<_> = [natural, &built]
        .into_iter()
        .filter_map(|solid| Some(seen_through(caves.get(solid)?, Vec3::ZERO, -0.5)))
        .collect();
    let echoes: Vec<_> = echoes.into_iter().flatten().map(|e| caves.add(e)).collect();
    for mesh in rock() {
        let mesh = meshes.add(mesh);
        let here = |material: &Handle<_>| {
            (
                WarmUp,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::default(),
            )
        };
        commands.spawn(here(natural));
        // Painted rock has one shader for all.
        if live {
            commands.spawn(here(&built));
        }
        for echo in &echoes {
            commands.spawn((here(echo), Unshadowed::default()));
        }
    }
}

/// A patch of cave floor, meshed the way the dungeon is.
fn rock() -> Vec<Mesh> {
    let mut cave = crate::cave::CaveWorld::default();
    let mut solids = HashMap::new();
    let mut open = HashMap::new();
    for x in 0..3 {
        for z in 0..3 {
            let key = (x + 3 * z) as u64;
            let solid = crate::cave::Solid {
                seen: true,
                lit: true,
                key,
            };
            solids.insert(IVec3::new(x, -1, z), solid);
            open.insert(IVec3::new(x, 0, z), crate::lighting::Appearance::Lit);
        }
    }
    let chunks = cave.update(solids, open, HashSet::new());
    let mut meshes = Vec::new();
    for chunk in chunks {
        let built = cave.build(chunk);
        meshes.extend(built.rock);
        meshes.extend(built.styled_rock.into_iter().map(|(_, mesh)| mesh));
    }
    meshes
}

/// One dressed figure and a few props, which between them wear every kind of
/// model surface. Pipelines compile when a mesh first draws, on the frame that
/// draws it, so without these the first monster of each kind stalls the fight.
fn spawn_models(
    commands: &mut Commands,
    library: &mut crate::props::PropLibrary,
    meshes: &mut Assets<Mesh>,
) {
    use tor_client_3d_model::{CreatureModel, ItemModel, ItemSurface};
    let figure = commands
        .spawn((
            WarmUp,
            Transform::from_xyz(-0.3, 0.0, 0.0),
            Visibility::default(),
        ))
        .id();
    let look = crate::creatures::Look::of(CreatureModel::Hobgoblin, 0);
    crate::creatures::spawn(commands, library, meshes, figure, &look);
    for (index, kind) in [ItemModel::Fruit, ItemModel::LongSword, ItemModel::Tablet]
        .into_iter()
        .enumerate()
    {
        let model = library.item_surface(kind, ItemSurface::default(), meshes);
        commands
            .spawn((
                WarmUp,
                Transform::from_xyz(index as f32 * 0.4, 0.0, 0.6),
                Visibility::default(),
            ))
            .with_children(|parent| model.attach(parent));
    }
}

const LAYOUTS: usize = 6;

/// Every vertex layout a figure or prop is drawn with, and whether it is
/// posed by joints. The commonest come first, for a player in a hurry.
/// The place of joined rigid limbs among the [`swatch_layouts`].
const JOINTED: usize = 1;

pub(crate) fn swatch_layouts() -> [(Mesh, bool); LAYOUTS] {
    let plain = crate::graphics::painted_triangles(
        vec![[0.0, 0.0, 0.0], [0.02, 0.0, 0.0], [0.0, 0.02, 0.0]],
        vec![[0.0, 0.0, 1.0]; 3],
        vec![[1.0; 4]; 3],
    )
    .with_inserted_indices(bevy::mesh::Indices::U32(vec![0, 1, 2]));
    let cloth = plain
        .clone()
        .with_inserted_attribute(crate::surface::REST_POSITION, vec![[0.0_f32; 3]; 3]);
    let soft = plain
        .clone()
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            bevy::mesh::VertexAttributeValues::Uint16x4(vec![[0; 4]; 3]),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_JOINT_WEIGHT,
            vec![[1.0_f32, 0.0, 0.0, 0.0]; 3],
        );
    let packed = |mesh: &Mesh| {
        let mut mesh = mesh.clone();
        crate::creatures::pack_shading(&mut mesh);
        mesh
    };
    [
        (packed(&plain), false),
        // Batches of rigid limbs exist only packed, and cloth that the CPU
        // deforms only as built.
        (packed(&crate::creatures::joined(&plain)), true),
        (packed(&soft), true),
        (plain, false),
        (cloth, false),
        (soft, true),
    ]
}

/// A speck of every surface in one layout, so no creature is the first to
/// need a shader. Specks of one kind share a pipeline and cost next to nothing.
fn spawn_swatch(
    commands: &mut Commands,
    layout: usize,
    library: &crate::props::PropLibrary,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
    let shared = commands
        .spawn((
            WarmUp,
            Transform::from_xyz(0.2, 0.3, 0.4),
            Visibility::default(),
        ))
        .id();
    // Rock and figures seen no more keep their shape in one flat color.
    let unseen = commands
        .spawn((
            WarmUp,
            Appearance::Undisclosed,
            Transform::from_xyz(0.2, 0.4, 0.4),
            Visibility::default(),
        ))
        .id();
    // The dead dissolve, which blends every surface they wear.
    let dissolving = commands
        .spawn((
            WarmUp,
            crate::lighting::CorpseOpacity(0.5),
            Transform::from_xyz(0.2, 0.5, 0.4),
            Visibility::default(),
        ))
        .id();
    // The soft shadow under a figure is drawn unlit and blended.
    let contact = materials.add(StandardMaterial {
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let surfaces = library.materials.model_surfaces().map(|(m, _)| m.clone());
    let (mesh, posed) = swatch_layouts()
        .into_iter()
        .nth(layout)
        .expect("a swatch layout");
    let mesh = meshes.add(mesh);
    let joined = library.materials.joined().clone();
    let mut worn: Vec<_> = [shared, dissolving]
        .into_iter()
        .flat_map(|root| surfaces.iter().map(move |material| (root, material)))
        .collect();
    if layout == JOINTED {
        worn.extend([shared, dissolving, unseen].map(|root| (root, &joined)));
    }
    if !posed {
        worn.extend([(shared, &contact), (unseen, &surfaces[0])]);
    }
    let specks: Vec<_> = worn
        .into_iter()
        .map(|(root, material)| {
            commands
                .spawn((
                    PackedCopy,
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    bevy::camera::visibility::NoFrustumCulling,
                    ChildOf(root),
                ))
                .id()
        })
        .collect();
    if posed {
        commands.queue(move |world: &mut World| {
            let inverse_bindposes = world
                .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
                .add(SkinnedMeshInverseBindposes::from(vec![Mat4::IDENTITY; 4]));
            for speck in specks {
                if let Ok(mut speck) = world.get_entity_mut(speck) {
                    speck.insert(SkinnedMesh {
                        inverse_bindposes: inverse_bindposes.clone(),
                        joints: vec![shared; 4],
                    });
                }
            }
        });
    }
}

/// The torch stays dark until play, and its shadows have shaders of their own.
fn spawn_lamp(commands: &mut Commands) {
    commands.spawn((
        WarmUp,
        PointLight {
            intensity: 1_000.0,
            range: 6.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(0.0, 1.5, 0.0),
    ));
}

/// The worker packs the vertices of finished models, a second layout that
/// needs pipelines of its own. Draw a packed copy beside each warm-up part.
#[allow(clippy::type_complexity)]
fn pack(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    roots: Query<(), With<WarmUp>>,
    parents: Query<&ChildOf>,
    parts: Query<
        (
            Entity,
            &Mesh3d,
            &Transform,
            &ChildOf,
            Option<&MeshMaterial3d<StandardMaterial>>,
            Option<&MeshMaterial3d<crate::surface::ModelMaterial>>,
            Option<&bevy::mesh::skinning::SkinnedMesh>,
        ),
        Added<Mesh3d>,
    >,
    packed: Query<(), With<PackedCopy>>,
) {
    if roots.is_empty() {
        return;
    }
    for (entity, mesh, transform, parent, standard, model, skin) in &parts {
        let warming = parents.iter_ancestors(entity).any(|at| roots.contains(at));
        if !warming || packed.contains(entity) {
            continue;
        }
        let Some(mut copy) = meshes
            .get(&mesh.0)
            .filter(|mesh| mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).is_ok())
            .cloned()
        else {
            continue;
        };
        crate::creatures::pack_shading(&mut copy);
        let mut twin = commands.spawn((
            PackedCopy,
            Mesh3d(meshes.add(copy)),
            *transform,
            ChildOf(parent.parent()),
        ));
        if let Some(material) = standard {
            twin.insert(material.clone());
        }
        if let Some(material) = model {
            twin.insert(material.clone());
        }
        if let Some(skin) = skin {
            twin.insert(skin.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rock_drawn_early_has_the_layout_of_the_dungeons_rock() {
        let warm = rock();
        assert!(!warm.is_empty());
        let mut cave = crate::cave::CaveWorld::default();
        let solid = crate::cave::Solid {
            seen: true,
            lit: true,
            key: 7,
        };
        let dungeon = cave
            .update(
                [(IVec3::ZERO, solid)].into(),
                [(IVec3::Y, crate::lighting::Appearance::Lit)].into(),
                HashSet::new(),
            )
            .into_iter()
            .find_map(|chunk| {
                let built = cave.build(chunk);
                let styled = built.styled_rock.into_iter().map(|(_, mesh)| mesh).next();
                built.rock.or(styled)
            })
            .expect("one cell of rock has a mesh");
        let layout = |mesh: &Mesh| {
            mesh.attributes()
                .map(|(attribute, _)| (attribute.name, attribute.format))
                .collect::<Vec<_>>()
        };
        for mesh in &warm {
            assert_eq!(layout(mesh), layout(&dungeon));
        }
        // What stood here before compiled a pipeline nothing used.
        assert_ne!(layout(&Cuboid::default().into()), layout(&dungeon));
    }

    /// The whole path a part takes in one frame. Without a light state the
    /// last step swapped in the flat material of things out of sight, and the
    /// first fight then waited for the real shaders.
    #[test]
    fn a_figure_drawn_early_wears_the_materials_of_the_game() {
        use crate::surface::{ModelMaterial, SurfaceRecipe};
        let mut models = Assets::<ModelMaterial>::default();
        let worn = models.add(SurfaceRecipe::SKIN.to_model_material(None, true));
        let mut app = App::new();
        app.insert_resource(models)
            .add_systems(Update, crate::lighting::shade_models);
        let root = app.world_mut().spawn(WarmUp).id();
        let part = app
            .world_mut()
            .spawn((MeshMaterial3d(worn.clone()), ChildOf(root)))
            .id();
        app.update();
        let after = app.world().get::<MeshMaterial3d<ModelMaterial>>(part);
        assert_eq!(after.unwrap().0, worn);
    }

    fn drawn_early(world: &mut World) {
        let mut standard = Assets::<StandardMaterial>::default();
        let mut caves = Assets::<crate::cave::CaveMaterial>::default();
        let mut meshes = Assets::<Mesh>::default();
        let library =
            crate::props::PropLibrary::new(crate::props::PropMaterials::new(&mut standard));
        let rock = caves.add(crate::terrain_material(
            CaveSurface::Sculpted.cave_params(),
            0.9,
        ));
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut commands = Commands::new(&mut queue, world);
        spawn_rock(&mut commands, &rock, true, &mut meshes, &mut caves);
        for layout in 0..LAYOUTS {
            spawn_swatch(&mut commands, layout, &library, &mut meshes, &mut standard);
        }
        queue.apply(world);
        world.insert_resource(caves);
    }

    /// Stepping onto another plane showed bare mist until shaders arrived.
    #[test]
    fn rock_seen_from_another_plane_is_drawn_early() {
        let mut world = World::new();
        drawn_early(&mut world);
        let mut rock = world.query_filtered::<(
            &MeshMaterial3d<crate::cave::CaveMaterial>,
            Has<bevy::light::NotShadowReceiver>,
        ), With<WarmUp>>();
        let caves = world.resource::<Assets<crate::cave::CaveMaterial>>();
        let mut kinds = HashSet::new();
        for (material, unshadowed) in rock.iter(&world) {
            let material = caves.get(&material.0).unwrap();
            let blended = material.base.alpha_mode == AlphaMode::Blend;
            assert_eq!(blended, unshadowed);
            let natural = material.extension.params.light.w == 0.0;
            kinds.insert((natural, blended, material.extension.params.echo.w < 0.0));
        }
        for natural in [true, false] {
            for (blended, veil) in [(false, false), (true, false), (true, true)] {
                assert!(kinds.contains(&(natural, blended, veil)));
            }
        }
    }

    /// A corpse once vanished while the shaders of its fading compiled.
    #[test]
    fn every_surface_is_drawn_early_as_the_dead_wear_it() {
        let mut world = World::new();
        drawn_early(&mut world);
        let mut roots = world
            .query_filtered::<(&Children, Has<crate::lighting::CorpseOpacity>), With<WarmUp>>();
        let mut specks = [const { Vec::new() }; 2];
        for (children, dissolving) in roots.iter(&world) {
            for child in children {
                let mesh = world.get::<Mesh3d>(*child).unwrap().0.id();
                let worn = world
                    .get::<MeshMaterial3d<StandardMaterial>>(*child)
                    .unwrap();
                specks[usize::from(dissolving)].push((mesh, worn.0.id()));
            }
        }
        let [living, dead] = specks;
        assert!(dead.len() >= 2 * LAYOUTS);
        assert!(dead.iter().all(|speck| living.contains(speck)));
        let layouts: HashSet<_> = dead.iter().map(|(mesh, _)| *mesh).collect();
        assert_eq!(layouts.len(), LAYOUTS);
    }

    /// The renderer compiles on other threads, so a drawn frame proves nothing.
    #[test]
    fn play_waits_for_every_shader_but_not_forever() {
        let mut app = App::new();
        let compiling = Compiling(Arc::new(AtomicUsize::new(3)));
        app.insert_resource(compiling.clone())
            .init_resource::<Presented>()
            .init_resource::<Time<Real>>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<crate::cave::CaveMaterial>>()
            .insert_resource(Progress::Drawing(LAYOUTS, 0))
            .add_systems(Update, advance);
        app.world_mut().spawn(WarmUp);
        let mut frame = |seconds: f32| {
            app.world().resource::<Presented>().record();
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(std::time::Duration::from_secs_f32(seconds));
            app.update();
            app.world().resource::<Progress>().done()
        };
        for _ in 0..20 {
            assert!(!frame(0.1));
        }
        compiling.0.store(0, Ordering::Release);
        assert!(frame(0.1));

        compiling.0.store(1, Ordering::Release);
        *app.world_mut().resource_mut::<Progress>() = Progress::Drawing(LAYOUTS, 0);
        app.update();
        assert!(!app.world().resource::<Progress>().done());
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(PATIENCE);
        app.update();
        assert!(app.world().resource::<Progress>().done());
    }

    /// The title screen's order: a part is added one frame and packed the
    /// next, after the renderer has taken its vertices.
    #[test]
    fn a_part_the_renderer_already_took_is_left_alone() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .add_systems(Update, pack);
        let part = |world: &mut World, extracted: bool| {
            let mut mesh = rock().remove(0);
            mesh.asset_usage = bevy::asset::RenderAssetUsages::RENDER_WORLD;
            if extracted {
                mesh.take_gpu_data().unwrap();
            }
            let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
            let root = world.spawn((WarmUp, Transform::default())).id();
            world.spawn((Mesh3d(mesh), Transform::default(), ChildOf(root)));
        };
        part(app.world_mut(), true);
        part(app.world_mut(), false);
        app.update();
        app.update();
        let mut copies = app.world_mut().query::<&PackedCopy>();
        assert_eq!(copies.iter(app.world()).count(), 1);
    }
}
