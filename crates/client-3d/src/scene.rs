//! Reconcile disclosed views into render entities.
use super::*;
pub(crate) mod plane_echoes;
use std::time::Instant;
use tor_client_3d_model::ItemSurface;
#[cfg(test)]
mod tests;

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct SceneAssets<'w> {
    palette: ResMut<'w, Palette>,
    meshes: ResMut<'w, Assets<Mesh>>,
    cave_materials: ResMut<'w, Assets<CaveMaterial>>,
    library: ResMut<'w, PropLibrary>,
}

pub(super) struct PublicEffectBody {
    descriptor: tor_protocol::PublicEffectView,
    offset: IVec3,
    root: Entity,
}

/// Replace observed effects atomically. Missing means no longer disclosed, not
/// necessarily ended in the world. A deadline is server time, never a wall timer.
fn reconcile_public_effects(
    commands: &mut Commands,
    game: &mut Game,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    effects: &[tor_protocol::PublicEffectView],
) {
    let visible: HashSet<_> = effects
        .iter()
        .filter(|effect| {
            effect.presentation.form != tor_protocol::EffectAppearance::StatusIndicator
        })
        .map(|effect| effect.id.as_str())
        .collect();
    game.public_effects.retain(|id, body| {
        if visible.contains(id.as_str()) {
            true
        } else {
            commands.entity(body.root).try_despawn();
            false
        }
    });
    for effect in effects
        .iter()
        .filter(|effect| visible.contains(effect.id.as_str()))
    {
        if game
            .public_effects
            .get(&effect.id)
            .is_some_and(|body| body.descriptor == *effect && body.offset == game.offset)
        {
            continue;
        }
        if let Some(old) = game.public_effects.remove(&effect.id) {
            commands.entity(old.root).try_despawn();
        }
        let points: Vec<Vec<Vec3>> = effect
            .segments
            .iter()
            .map(|segment| {
                segment
                    .iter()
                    .map(|point| stand(ivec(*point) + game.offset) + Vec3::Y * 0.55)
                    .collect()
            })
            .collect();
        let root = creatures::public_effect(
            commands,
            library,
            meshes,
            effect.presentation.form,
            effect.presentation.visual,
            &points,
        );
        game.public_effects.insert(
            effect.id.clone(),
            PublicEffectBody {
                descriptor: effect.clone(),
                offset: game.offset,
                root,
            },
        );
    }
}

type TransientEffects = Or<(With<creatures::Bolt>, With<creatures::Fade>)>;

#[expect(
    clippy::too_many_arguments,
    reason = "a Bevy system names each resource it reads; grouping them would hide which"
)]
pub(super) fn receive(
    mut commands: Commands,
    time: Res<Time>,
    net: Res<Net>,
    mut game: ResMut<Game>,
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
    effects: Query<Entity, TransientEffects>,
    assets: SceneAssets,
    mut echo_scene: Local<plane_echoes::EchoScene>,
    mut generics: Option<ResMut<creatures::loading::GenericStandIns>>,
    mut pursuit: Option<ResMut<interact::Pursuit>>,
    mut panel: Option<ResMut<interact::Panel>>,
    settings: Res<crate::settings::Settings>,
) {
    if game.capture.is_some() {
        return;
    }
    let SceneAssets {
        mut palette,
        mut meshes,
        mut cave_materials,
        mut library,
    } = assets;
    use tor_client_common::compositor::Silence;
    const WALK_DELAY: &str = "Waiting for your walk to finish.";
    const PICTURE_DELAY: &str = "Waiting for a clear view.";
    const ACTION_DELAY: &str = "Still waiting. Your action may have worked.";
    const FAILED_DELAY: &str = "That failed. Waiting for your next turn.";
    // Once input is released, pursuit treats a remaining status as a
    // refusal and may retry. Delays must neither cause a retry nor replace
    // a real refusal received before the final picture or permissions.
    let waiting = |game: &Game| {
        matches!(
            game.status.as_str(),
            WALK_DELAY | PICTURE_DELAY | ACTION_DELAY | FAILED_DELAY
        )
    };
    let delay = |game: &mut Game, message: &str| {
        if game.status.is_empty() || waiting(game) {
            game.status = message.into();
        }
    };
    let finish = |game: &mut Game| {
        game.busy = false;
        if waiting(game) {
            game.status.clear();
        }
    };
    let events = net.0.lock().unwrap().frame_events();
    for event in events {
        match event {
            NetEvent::Ready => finish(&mut game),
            NetEvent::Arrived(_receipt) => finish(&mut game),
            NetEvent::JourneyDelayed => delay(&mut game, WALK_DELAY),
            NetEvent::PictureDelayed => delay(&mut game, PICTURE_DELAY),
            // The 3D window has no filter editor. Ready still releases input.
            NetEvent::AutoPickup {
                revision: _revision,
                applied: _applied,
            } => {}
            NetEvent::Advancement(view) => {
                game.advancement.clone_from(&view.lines);
                game.advancement_view = *view;
                game.advancement_serial += 1;
            }
            NetEvent::Charts(lines) => game.charts = lines,
            NetEvent::Projectile(prompt) => {
                // A chosen delivery waits for its target cell or direction;
                // auto-close the inventory panel so the 3D battlefield is clear.
                let aiming = prompt.as_ref().is_some_and(|p| p.aiming);
                let range = prompt.as_ref().and_then(|p| p.range);
                if aiming {
                    game.aiming = Some(crate::Aim::Projectile { range });
                    game.status = "Aim — click a target or press a direction. Esc cancels.".into();
                    if let Some(panel) = panel.as_deref_mut() {
                        panel.open = false;
                    }
                } else if matches!(game.aiming, Some(crate::Aim::Projectile { .. })) {
                    game.aiming = None;
                }
                game.projectile = prompt;
            }
            NetEvent::Delayed(Silence::Unanswered) => delay(&mut game, ACTION_DELAY),
            NetEvent::Delayed(Silence::FailedWithoutPermissions) => delay(&mut game, FAILED_DELAY),
            NetEvent::StorageWarning(text)
                if !game.status.is_empty()
                    || pursuit.as_deref().is_some_and(interact::Pursuit::active) =>
            {
                // A background warning never means that the last blow
                // missed. Preserve any refusal or wait in the status line.
                record_line(&mut game, text);
            }
            NetEvent::SaveRefused(text) => {
                // No retry without fresh input, including a pursuit that
                // already reached its target or a tap made before the refusal
                // was known. Ready releases the input lock.
                game.queued = None;
                if let Some(pursuit) = pursuit.as_deref_mut() {
                    *pursuit = interact::Pursuit::default();
                }
                show_status(&mut game, text);
            }
            NetEvent::Status(text) | NetEvent::StorageWarning(text) => show_status(&mut game, text),
            NetEvent::Fatal(text) => {
                echo_scene.clear(&mut commands);
                for (_, effect) in game.public_effects.drain() {
                    commands.entity(effect.root).try_despawn();
                }
                game.status = text;
                game.fatal = true;
            }
            NetEvent::View(view) => {
                // Authoritative input state updates immediately; visual scene commits
                // atomically in strict FIFO order through `presentation_queue`.
                game.authority.update(&view);
                game.presentation_queue.push_back(view);
            }
        }
    }
    let frame_end = if !game.presentation_queue.is_empty()
        && bodies.iter().any(|body| body.own && body.walk.walking())
    {
        game.playback.buffered_frame_end(time.elapsed_secs_f64())
    } else {
        game.playback.now
    };
    while let Some(next) = game.presentation_queue.front() {
        let own_walking = bodies
            .iter()
            .any(|body| body.own && body.walk.holds_view(frame_end, game.playback.skips));
        let commit_now = game.view.is_none()
            || game.flush_presentation
            || !next.has_control
            || !own_walking
            || next.events.iter().any(|e| matches!(e, Happening::Died(_)));
        if !commit_now {
            break;
        }
        let mut view = game.presentation_queue.pop_front().unwrap();
        if game.acted && !game.busy && (!view.activity.spans.is_empty() || !view.events.is_empty())
        {
            game.late_timeline_views += 1;
        }
        let profile_started = props::profile_builds().then(Instant::now);
        align(&mut commands, &mut game, &view);
        if game.snap_camera {
            for effect in &effects {
                commands.entity(effect).try_despawn();
            }
        }
        present_narration(&mut game, &mut view);
        let feet = ivec(view.feet) + game.offset;
        if !view.has_control {
            // A coalesced relocation has no disclosed path through the intervening cells.
            game.snap_camera |= (feet - game.feet_world).abs().max_element() > 1;
            if game
                .view
                .as_ref()
                .is_some_and(|previous| previous.has_control)
            {
                game.playback.skip();
                for mut body in &mut bodies {
                    body.walk = Default::default();
                }
            }
        }
        game.feet_world = feet;
        if std::env::var_os("TOR_3D_DEBUG").is_some() {
            eprintln!(
                "feet {:?} offset {:?} actors {:?}",
                view.feet,
                game.offset,
                view.actors
                    .iter()
                    .map(|a| (a.position, a.is_self, a.name.as_str()))
                    .collect::<Vec<_>>()
            );
        }
        let cells_started = profile_started.map(|_| Instant::now());
        build_cells(
            &mut commands,
            &mut game,
            &mut palette,
            &mut library,
            &mut meshes,
            &mut cave_materials,
            &view,
        );
        echo_scene.update(
            &mut commands,
            &mut meshes,
            &mut cave_materials,
            &mut palette,
            &game,
            &view,
        );
        let cells_ms = cells_started.map(|time| time.elapsed().as_secs_f64() * 1000.0);
        reconcile_public_effects(
            &mut commands,
            &mut game,
            &mut library,
            &mut meshes,
            &view.public_effects,
        );
        let fresh = game.last_revision != Some(view.revision);
        game.last_revision = Some(view.revision);
        // A fetch errand stops for a wound, or for a newcomer the
        // player's settings say should interrupt.
        if let Some(before) = &game.view {
            let hurt =
                matches!((before.hp, view.hp), (Some((was, _)), Some((now, _))) if now < was);
            let present = crate::settings::in_view(before);
            let interrupting = crate::settings::newcomers(&present, &view)
                .any(|actor| settings.interrupts(actor.hostile, game.seen.contains(&actor.id)));
            if hurt || interrupting {
                if let Some(pursuit) = pursuit.as_deref_mut() {
                    pursuit.interrupt();
                }
            }
        }
        let offset = game.offset;
        let mut happened = plan_events(&view, offset);
        if fresh {
            if let Some(before) = &game.view {
                let harm = tor_client_3d_model::observed_harm(before, &view);
                happened.extend(harm.into_iter().map(|id| Happening::Hurt(id).into()));
            }
        }
        // Start each blow early enough that its impact frame lands on
        // the strike's own tick.
        let lead = happened
            .iter()
            .map(|event| f64::from(event.lead()))
            .fold(0.0, f64::max);
        let discontinuous = game.discontinuous_snap;
        // Ordered spatial facts are injected once by net, not replayed from
        // retained picture history. They can arrive without a new revision.
        let timed = if discontinuous {
            Vec::new()
        } else if view.has_control {
            game.playback.time_view(&view.activity, happened, lead)
        } else {
            // External controllers do not wait for our playback. Keep bodies
            // on the presented picture and release its effects with the view.
            game.pending.extend(happened);
            Vec::new()
        };
        let walking = if discontinuous {
            HashMap::new()
        } else {
            crate::playback::walking_from(&view, &game, &bodies)
        };
        let actors_started = profile_started.map(|_| Instant::now());
        if let Some(generics) = generics.as_deref_mut() {
            generics.set_palette(&view.palette_creatures);
        }
        build_actors(
            &mut commands,
            &mut game,
            &palette,
            &mut library,
            &mut meshes,
            generics.as_deref_mut(),
            &view,
            &mut bodies,
            &mut actor_states,
        );
        crate::playback::start_walks(&game, view.picture_sequence, timed, &walking, &mut bodies);
        crate::playback::pace_travel(&mut game, &view, &mut bodies);
        let actors_ms = actors_started.map(|time| time.elapsed().as_secs_f64() * 1000.0);
        let items_started = profile_started.map(|_| Instant::now());
        build_items(&mut commands, &mut game, &mut library, &mut meshes, &view);
        if let (Some(started), Some(cells), Some(actors), Some(items)) =
            (profile_started, cells_ms, actors_ms, items_started)
        {
            eprintln!(
                        "3d_scene_build view={} actors={} cells_ms={cells:.3} actors_ms={actors:.3} items_ms={:.3} total_ms={:.3}",
                        game.view_serial + 1,
                        view.actors.len(),
                        items.elapsed().as_secs_f64() * 1000.0,
                        started.elapsed().as_secs_f64() * 1000.0,
                    );
        }
        // Remembered after this view's decisions: a mob is unseen until now.
        let sighted = crate::settings::in_view(&view);
        game.seen.extend(sighted);
        game.view = Some(*view);
        game.view_serial += 1;
    }
    game.flush_presentation = false;
}

/// Spectators read each visual outcome when the corresponding dungeon is available.
/// Administrative views carry no narration; two identical outcomes are still two events.
fn present_narration(game: &mut Game, view: &mut View) {
    game.pending_narration.append(&mut view.narration);
    if !view.has_control && !view.picture_current {
        return;
    }
    for line in std::mem::take(&mut game.pending_narration) {
        record_line(game, line);
    }
}

fn show_status(game: &mut Game, text: String) {
    if std::env::var_os("TOR_3D_DEBUG").is_some() {
        eprintln!("status: {text}");
    }
    game.status = text;
}

fn record_line(game: &mut Game, line: String) {
    if std::env::var_os("TOR_3D_DEBUG").is_some() {
        eprintln!("log: {line}");
    }
    game.log.push_back(line.replace('\u{b7}', "|"));
    game.log_received += 1;
    while game.log.len() > 200 {
        game.log.pop_front();
    }
}

/// Clear every scene-local cache when the disclosed chart no longer anchors it.
fn align(commands: &mut Commands, game: &mut Game, view: &View) {
    let new_scope = game
        .view
        .as_ref()
        .is_none_or(|old| old.context != view.context || old.branch != view.branch);
    if new_scope {
        commands.insert_resource(interact::Pursuit::default());
        commands.insert_resource(interact::Panel::default());
        commands.insert_resource(interact::Hover::default());
        game.hurt = 0.0;
        game.pending_hurts.clear();
        game.flush_presentation = false;
        game.status.clear();
        game.log.clear();
        game.pending_narration.clear();
        game.view = None;
        game.playback.reset();
        game.seen.clear();
        game.remembered_styles.clear();
        game.journey = None;
    }
    let change = game
        .frame
        .observe(&view.visible, &view.context, &view.branch);
    game.offset = ivec(change.offset);
    if !change.discontinuous {
        return;
    }
    game.remembered_support.clear();
    if new_scope {
        for (_, entity) in game.actors.drain() {
            commands.entity(entity).try_despawn();
        }
        for (_, dormant) in game.dormant_actors.drain() {
            commands.entity(dormant.entity).try_despawn();
        }
        for entity in game.labels.drain() {
            commands.entity(entity).try_despawn();
        }
        game.hands.clear();
        game.held.clear();
        game.discontinuous_snap = false;
    } else {
        // Same session/branch discontinuous jump (plane shift, stairs, teleport):
        // keep actor entities alive so build_actors reconciles co-present actors
        // in-place and parks departing ones in the dormant pool without reloading.
        game.discontinuous_snap = true;
    }
    for (_, (entity, _, _)) in game.cells.drain() {
        commands.entity(entity).try_despawn();
    }
    for (_, entity) in game.chunks.drain() {
        commands.entity(entity).try_despawn();
    }
    for entity in game.items.drain(..) {
        commands.entity(entity).try_despawn();
    }
    game.ground.clear();
    for (_, body) in game.corpses.drain() {
        commands.entity(body.entity).try_despawn();
    }
    for body in game.dying.drain(..) {
        commands.entity(body.entity).try_despawn();
    }
    game.cave = CaveWorld::default();
    game.terrain_built = None;
    game.pending_chunks.clear();
    game.door_leaves.clear();
    game.pending.clear();
    game.revealed_deaths.clear();
    // Scheduled playback belongs to the old frame; it cannot be mapped into this one.
    game.playback.reset();
    for (_, effect) in game.public_effects.drain() {
        commands.entity(effect.root).try_despawn();
    }
    game.last_revision = None;
    game.snap_camera = true;
}

fn look(cell: &tor_client_3d_model::Terrain<'_>, surface: crate::cave::CaveSurface) -> CellLook {
    if cell.door.is_some() {
        CellLook::Door {
            secret: cell.door_secret,
            surface,
        }
    } else if let Some(model) = cell.object_model {
        CellLook::Object(model)
    } else if cell.stairs_up {
        CellLook::StairsUp(surface)
    } else if cell.stairs_down {
        CellLook::StairsDown(surface)
    } else {
        CellLook::Trap(cell.trap.flatten(), surface)
    }
}

/// Choose a cardinal yaw rotation for a staircase so its overlapping entry
/// apron (`+Z` in model space) spills into an unblocked open neighbor cell,
/// preferring to back its upper/closed end (`-Z`) against a solid wall when present.
fn stair_orientation(b: IVec3, solids: &HashMap<IVec3, Solid>, blocked: &HashSet<IVec3>) -> f32 {
    // Candidate forward directions (+Z in local stair space) in camera-preferred order:
    // +Z (south, toward viewer), +X (east), -X (west), -Z (north).
    const CANDIDATES: [(IVec3, f32, IVec3); 4] = [
        (IVec3::Z, 0.0, IVec3::X),
        (IVec3::X, std::f32::consts::FRAC_PI_2, IVec3::Z),
        (IVec3::NEG_X, -std::f32::consts::FRAC_PI_2, IVec3::Z),
        (IVec3::NEG_Z, std::f32::consts::PI, IVec3::X),
    ];
    let mut best_turn = 0.0f32;
    let mut best_score = i32::MIN;
    for (fwd, turn, side) in CANDIDATES {
        let mut score = 0;
        let approach = b + fwd;
        if !solids.contains_key(&approach) {
            score += 4;
            if !blocked.contains(&approach) {
                score += 3;
            }
            if !solids.contains_key(&(b + side))
                && !solids.contains_key(&(b - side))
                && !blocked.contains(&(b + side))
                && !blocked.contains(&(b - side))
            {
                score += 1;
            }
        }
        if solids.contains_key(&(b - fwd)) {
            score += 2;
        }
        if score > best_score {
            best_score = score;
            best_turn = turn;
        }
    }
    best_turn
}

/// Grid (x, south, up) to Bevy cell coordinates (x, up, south).
fn bevy_cell(at: IVec3) -> IVec3 {
    IVec3::new(at.x, at.z, at.y)
}

// Keep the room open above the observer. An explicitly visible ceiling mark
// can remain along its actual wall, provided the supporting wall is disclosed
// all the way down to the normal cut height. Map memory is never an anchor.
fn roof_edges(
    view: &View,
    offset: IVec3,
) -> (HashMap<IVec3, crate::cave::RoofLip>, HashSet<IVec3>) {
    let visible: HashMap<_, _> = view
        .visible
        .iter()
        .filter(|c| c.wall && c.door.is_none())
        .map(|c| (ivec(c.position), c))
        .collect();
    let mut lips = HashMap::new();
    let mut high_walls = HashSet::new();
    for (&pos, &ceiling) in &visible {
        if pos.z < view.feet.z + 2 || ceiling.visible_faces & (1 << 4) == 0 {
            continue;
        }
        let atmo = view.face_atmosphere(ceiling, 4);
        let face = tor_client_common::atmosphere::resolve_face(ceiling, 4, atmo);
        let style = crate::cave::CaveStyle::from_atmosphere(atmo);
        for (step, wall_face) in [
            (IVec3::X, 0),
            (IVec3::NEG_X, 1),
            (IVec3::Y, 2),
            (IVec3::NEG_Y, 3),
        ] {
            let adjoining = pos + step;
            // A blind corner or door at any level breaks the attachment.
            let column = (view.feet.z + 1..pos.z).map(|z| IVec3::new(adjoining.x, adjoining.y, z));
            if !column.clone().all(|p| {
                visible
                    .get(&p)
                    .is_some_and(|wall| wall.visible_faces & (1 << wall_face) != 0)
            }) {
                continue;
            }
            if let Some(lip) = crate::cave::RoofLip::new(
                bevy_cell(step),
                style.surface,
                hash(&ceiling.key),
                ceiling.lit,
                &face.marks,
            ) {
                lips.insert(bevy_cell(pos + offset), lip);
                high_walls.extend(column);
                break;
            }
        }
    }
    (lips, high_walls)
}

/// The chart the terrain was last built from: everything `build_cells` reads.
pub(crate) struct BuiltTerrain {
    offset: IVec3,
    /// Cells pinned for items are only ever added, so their number tells.
    pinned: usize,
    feet: Position,
    visible: Vec<tor_protocol::CellView>,
    memory: Vec<tor_protocol::RememberedMapCell>,
    atmosphere: Option<tor_protocol::AtmosphereView>,
    cell_styles: Vec<tor_protocol::AtmosphereView>,
    object_models: std::collections::BTreeMap<Position, ItemModel>,
}

impl BuiltTerrain {
    fn of(view: &View, offset: IVec3, pinned: usize) -> Self {
        Self {
            offset,
            pinned,
            feet: view.feet,
            visible: view.visible.clone(),
            memory: view.memory.clone(),
            atmosphere: view.atmosphere.clone(),
            cell_styles: view.cell_styles.clone(),
            object_models: view.object_models.clone(),
        }
    }

    fn shows(&self, view: &View, offset: IVec3, pinned: usize) -> bool {
        self.offset == offset
            && self.pinned == pinned
            && self.feet == view.feet
            && self.visible == view.visible
            && self.memory == view.memory
            && self.atmosphere == view.atmosphere
            && self.cell_styles == view.cell_styles
            && self.object_models == view.object_models
    }
}

fn build_cells(
    commands: &mut Commands,
    game: &mut Game,
    palette: &mut Palette,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    cave_materials: &mut Assets<CaveMaterial>,
    view: &View,
) {
    let pins = game.cave.pin_items(
        view.items
            .iter()
            .map(|item| bevy_cell(ivec(item.position) + game.offset)),
    );
    // Most views in a fight move only creatures. The chart they stand in is
    // compared as a whole before any of it is hashed again.
    let pinned = pins.len();
    if game
        .terrain_built
        .as_ref()
        .is_some_and(|built| built.shows(view, game.offset, pinned))
    {
        return;
    }
    let mut solids = HashMap::new();
    let mut open = HashMap::new();
    let mut blocked = pins.clone();
    game.terrain_built = Some(BuiltTerrain::of(view, game.offset, pinned));
    let feet_z = view.feet.z;
    let (roof_lips, high_walls) = roof_edges(view, game.offset);
    let mut wanted: HashMap<IVec3, tor_client_3d_model::Terrain<'_>> = HashMap::new();
    let cells = view.terrain();
    let debug = std::env::var_os("TOR_3D_DEBUG").is_some();
    for cell in cells {
        let seen = cell.seen;
        let dz = cell.position.z - feet_z;
        if debug && (cell.stairs_up || cell.stairs_down) {
            eprintln!(
                "stairs: up={} down={} wall={} seen={seen} dz={dz} at={:?}",
                cell.stairs_up, cell.stairs_down, cell.wall, cell.position
            );
        }
        // Ceilings over the character's head would hide it from above.
        if dz >= 2 && !(cell.seen && high_walls.contains(&ivec(cell.position))) {
            continue;
        }
        let at = ivec(cell.position) + game.offset;
        if cell.wall && cell.door.is_none() {
            // Visible cells come first, so a fresh sighting wins.
            solids.entry(bevy_cell(at)).or_insert_with(|| Solid {
                seen,
                lit: cell.lit,
                key: hash(cell.key),
            });
            continue;
        }
        open.entry(bevy_cell(at))
            .or_insert(lighting::Appearance::terrain(seen, cell.lit));
        if cell.trap.is_some() && !(cell.door.is_some() || cell.stairs_up || cell.stairs_down) {
            // A trap lies on open floor; it does not block the way.
            wanted.entry(at).or_insert(cell);
            continue;
        }
        if !(cell.door.is_some() || cell.stairs_up || cell.stairs_down) {
            continue;
        }
        blocked.insert(bevy_cell(at));
        wanted.entry(at).or_insert(cell);
    }
    let mut prop_surfaces: HashMap<IVec3, crate::cave::CaveSurface> = HashMap::new();
    let mut cell_styles = HashMap::new();
    for cell in &view.visible {
        let grid_at = ivec(cell.position) + game.offset;
        let pos = bevy_cell(grid_at);
        if !cell.wall || cell.door.is_some() {
            game.remembered_support.remove(&pos);
            if cell.door.is_some() || cell.stairs_up || cell.stairs_down || cell.trap.is_some() {
                if let Some(atmo) = view.cell_atmosphere(cell) {
                    prop_surfaces.insert(
                        grid_at,
                        crate::cave::CaveStyle::from_atmosphere(Some(atmo)).surface,
                    );
                }
            }
            continue;
        }
        if let Some(atmo) = view.cell_atmosphere(cell) {
            let style = crate::cave::CaveStyle::from_atmosphere(Some(atmo));
            game.remembered_support
                .insert(pos, (cell.key.clone(), style.support_dir));
            if solids.get(&pos).is_some_and(|solid| solid.seen) {
                cell_styles.insert(pos, style);
            }
            // Material survives chart realignment. Keep a direction by key
            // alone only when all observations of that rock agree.
            let prior = game
                .remembered_styles
                .entry(cell.key.clone())
                .or_insert(style);
            let support_dir = if prior.support_dir == style.support_dir {
                style.support_dir
            } else {
                IVec3::ZERO
            };
            *prior = crate::cave::CaveStyle {
                support_dir,
                ..style
            };
        } else {
            game.remembered_styles.remove(&cell.key);
            game.remembered_support.remove(&pos);
        }
    }
    for cell in &view.memory {
        let pos = bevy_cell(ivec(cell.position) + game.offset);
        if !cell.wall || cell.door.is_some() || solids.get(&pos).is_none_or(|solid| solid.seen) {
            continue;
        }
        if let Some(mut style) = game.remembered_styles.get(&cell.key).copied() {
            // The same physical rock can appear through two rotated passages.
            // Its aligned sighting supplies the direction even when the key
            // alone is ambiguous.
            if let Some((_, direction)) = game
                .remembered_support
                .get(&pos)
                .filter(|(key, _)| key == &cell.key)
            {
                style.support_dir = *direction;
            }
            cell_styles.entry(pos).or_insert(style);
        }
    }
    let mut face_styles = HashMap::new();
    let mut scratch_marks: Vec<&str> = Vec::new();
    for cell in &view.visible {
        if !cell.wall || cell.visible_faces == 0 {
            continue;
        }
        let dz = cell.position.z - feet_z;
        if dz >= 2 && !high_walls.contains(&ivec(cell.position)) {
            continue;
        }
        let cell_atmo = view.cell_atmosphere(cell);
        if cell_atmo.is_none() && cell.face_overrides.is_empty() {
            continue;
        }
        let mut fs = crate::cave::FaceStyle::default();
        for face in 0..6u8 {
            if cell.visible_faces & (1u8 << face) == 0 {
                continue;
            }
            let face_atmo = view.face_atmosphere(cell, face);
            let (form, surface, finish, tone, overridden) =
                tor_client_common::atmosphere::resolve_face_into(
                    cell,
                    face,
                    face_atmo,
                    &mut scratch_marks,
                );
            fs.set_resolved_parts(face, form, &scratch_marks);
            let has_field_override = overridden
                && (surface != face_atmo.and_then(|a| a.surface.as_deref())
                    || finish != face_atmo.and_then(|a| a.finish.as_deref())
                    || tone != face_atmo.and_then(|a| a.tone.as_deref())
                    || (form != face_atmo.and_then(|a| a.form.as_deref())
                        && form != Some("shell.cut")));
            if has_field_override {
                let mut patched = face_atmo.cloned().unwrap_or_default();
                patched.form = form.map(str::to_owned);
                patched.surface = surface.map(str::to_owned);
                patched.finish = finish.map(str::to_owned);
                patched.tone = tone.map(str::to_owned);
                fs.set_face_style(
                    face,
                    crate::cave::CaveStyle::from_atmosphere(Some(&patched)),
                );
            } else if face_atmo != cell_atmo {
                fs.set_face_style(face, crate::cave::CaveStyle::from_atmosphere(face_atmo));
            }
        }
        if fs != crate::cave::FaceStyle::default() {
            fs.disclosed_faces = cell.visible_faces;
            let at = ivec(cell.position) + game.offset;
            face_styles.insert(bevy_cell(at), fs);
        }
    }
    let started = std::time::Instant::now();
    let mut dirty = game.cave.update(solids, open, blocked);
    dirty.extend(game.cave.update_cutaway(feet_z + game.offset.z, roof_lips));
    dirty.extend(game.cave.update_styles(cell_styles, face_styles));
    let count = dirty.len();
    game.pending_chunks.extend(dirty);
    if game.chunks.is_empty() {
        // Nothing is drawn yet: show the first scene whole.
        if let Some(atlas) = &mut palette.atlas {
            atlas.clear();
        }
        publish_chunks(commands, game, palette, meshes, cave_materials, usize::MAX);
    }
    if props::profile_builds() {
        eprintln!(
            "3d_cave_update blockers={} chunks={count} ms={:.3}",
            game.cave.blocked.len(),
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
    if debug {
        eprintln!(
            "cave: {count} chunks in {:.1} ms",
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
    let wanted: HashMap<IVec3, (CellLook, tor_client_3d_model::Terrain<'_>)> = wanted
        .into_iter()
        .map(|(at, cell)| {
            let b = bevy_cell(at);
            let surface = prop_surfaces
                .get(&at)
                .copied()
                .or_else(|| {
                    game.cave
                        .cell_styles
                        .get(&(b - IVec3::Y))
                        .map(|style| style.surface)
                })
                .unwrap_or_else(|| {
                    crate::cave::CaveStyle::from_atmosphere(view.atmosphere.as_ref()).surface
                });
            (at, (look(&cell, surface), cell))
        })
        .collect();
    let door_leaves = &mut game.door_leaves;
    game.cells.retain(|at, (entity, current, remembered)| {
        let keep = wanted
            .get(at)
            .is_some_and(|(look, cell)| look == current && cell.seen != *remembered);
        if !keep {
            commands.entity(*entity).despawn();
            door_leaves.remove(at);
        }
        keep
    });
    let doors: HashSet<IVec3> = wanted
        .iter()
        .filter(|(_, (look, _))| matches!(look, CellLook::Door { .. }))
        .map(|(at, _)| *at)
        .collect();
    for (at, (look, cell)) in &wanted {
        let at = *at;
        let appearance = lighting::Appearance::terrain(cell.seen, cell.lit);
        let remembered = !cell.seen;
        if let Some((entity, _, _)) = game.cells.get(&at) {
            appearance.apply(commands, *entity);
            commands.entity(*entity).insert(crate::picking::Pick(
                tor_client_3d_model::Focus::Cell(cell.position),
            ));
            continue;
        }
        let base = stand(at);
        use props::TerrainProp;
        let entity = match look {
            CellLook::Object(kind) => {
                let model = library.terrain(TerrainProp::Object(*kind), remembered, meshes);
                let scale = if *kind == ItemModel::Stairs {
                    1.0
                } else {
                    ITEM_SCALE
                };
                commands
                    .spawn((
                        Transform::from_translation(base).with_scale(Vec3::splat(scale)),
                        Visibility::default(),
                    ))
                    .with_children(|parent| model.attach(parent))
                    .id()
            }
            CellLook::Door { secret, surface } => {
                // A door two cells high is drawn once, from its lower cell.
                if doors.contains(&(at - IVec3::Z)) {
                    continue;
                }
                let b = bevy_cell(at);
                let walls_x = [IVec3::X, IVec3::NEG_X]
                    .iter()
                    .any(|d| game.cave.solids.contains_key(&(b + *d)));
                let turn = if walls_x {
                    0.0
                } else {
                    std::f32::consts::FRAC_PI_2
                };
                let open = cell.door == Some(true);
                let (frame_prop, leaf_prop) = if *secret {
                    (
                        TerrainProp::SecretDoorFrame(*surface),
                        TerrainProp::SecretDoorLeaf(*surface),
                    )
                } else {
                    (
                        TerrainProp::DoorFrame(*surface),
                        TerrainProp::DoorLeaf(*surface),
                    )
                };
                let frame = library.terrain(frame_prop, remembered, meshes);
                let leaf_model = library.terrain(leaf_prop, remembered, meshes);
                let leaf = commands
                    .spawn((
                        DoorLeaf { open },
                        Transform::from_xyz(-0.41, 0.0, 0.0).with_rotation(leaf_rotation(open)),
                        Visibility::default(),
                    ))
                    .with_children(|parent| leaf_model.attach(parent))
                    .id();
                game.door_leaves.insert(at, leaf);
                let light_color = props::architecture::door_light_color(*surface);
                commands
                    .spawn((
                        Transform::from_translation(base)
                            .with_rotation(Quat::from_rotation_y(turn)),
                        Visibility::default(),
                    ))
                    .with_children(|parent| {
                        frame.attach(parent);
                        if !*secret {
                            parent.spawn((
                                PointLight {
                                    color: light_color,
                                    intensity: 6_000.0,
                                    range: 4.0,
                                    ..default()
                                },
                                Transform::from_xyz(0.0, 1.7, 0.4),
                            ));
                        }
                    })
                    .add_child(leaf)
                    .id()
            }
            CellLook::Trap(family, surface) => {
                let model =
                    library.terrain(TerrainProp::Trap(*family, *surface), remembered, meshes);
                let base = stand_on(&game.cave, at);
                commands
                    .spawn((Transform::from_translation(base), Visibility::default()))
                    .with_children(|parent| model.attach(parent))
                    .id()
            }
            CellLook::StairsUp(surface) => {
                let model = library.terrain(TerrainProp::StairsUp(*surface), remembered, meshes);
                let turn = stair_orientation(bevy_cell(at), &game.cave.solids, &game.cave.blocked);
                let light_color = props::architecture::stair_up_light_color(*surface);
                commands
                    .spawn((
                        Transform::from_translation(base)
                            .with_rotation(Quat::from_rotation_y(turn)),
                        Visibility::default(),
                    ))
                    .with_children(|parent| {
                        model.attach(parent);
                        parent.spawn((
                            PointLight {
                                color: light_color,
                                intensity: 3_500.0,
                                range: 3.2,
                                ..default()
                            },
                            Transform::from_xyz(0.0, 0.95, 0.45),
                        ));
                    })
                    .id()
            }
            CellLook::StairsDown(surface) => {
                let model = library.terrain(TerrainProp::StairsDown(*surface), remembered, meshes);
                let turn = stair_orientation(bevy_cell(at), &game.cave.solids, &game.cave.blocked);
                let light_color = props::architecture::stair_down_light_color(*surface);
                commands
                    .spawn((
                        Transform::from_translation(base)
                            .with_rotation(Quat::from_rotation_y(turn)),
                        Visibility::default(),
                    ))
                    .with_children(|parent| {
                        model.attach(parent);
                        parent.spawn((
                            PointLight {
                                color: light_color,
                                intensity: 5_000.0,
                                range: 3.5,
                                ..default()
                            },
                            Transform::from_xyz(0.0, 0.25, 0.05),
                        ));
                    })
                    .id()
            }
        };
        commands.entity(entity).insert((
            appearance,
            crate::picking::Pick(tor_client_3d_model::Focus::Cell(cell.position)),
        ));
        game.cells.insert(at, (entity, *look, remembered));
    }
    // Doors already standing swing to their new state.
    for (at, (_, cell)) in &wanted {
        if let (Some(leaf), Some(door)) = (game.door_leaves.get(at), &cell.door) {
            commands.entity(*leaf).insert(DoorLeaf { open: *door });
        }
    }
    let _ = palette;
}

fn leaf_rotation(open: bool) -> Quat {
    Quat::from_rotation_y(if open { -1.5 } else { 0.0 })
}

/// Rebuild waiting rock over the next frames. Entering a room can change
/// dozens of chunks at once, and one frame that meshed them all would hold up
/// the step that revealed them.
#[allow(clippy::too_many_arguments)]
pub(super) fn stream_chunks(
    mut commands: Commands,
    mut game: ResMut<Game>,
    mut palette: ResMut<Palette>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut cave_materials: ResMut<Assets<CaveMaterial>>,
) {
    if game.pending_chunks.is_empty() {
        return;
    }
    // One batch for the pool, so a frame costs about one chunk per thread.
    let limit = bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default)
        .thread_num()
        .clamp(2, 8);
    publish_chunks(
        &mut commands,
        &mut game,
        &mut palette,
        &mut meshes,
        &mut cave_materials,
        limit,
    );
}

/// Rebuild up to `limit` waiting chunks, the nearest to the character first.
/// Each is meshed from the cave as it is known now, however long it waited.
fn publish_chunks(
    commands: &mut Commands,
    game: &mut Game,
    palette: &mut Palette,
    meshes: &mut Assets<Mesh>,
    cave_materials: &mut Assets<CaveMaterial>,
    limit: usize,
) {
    let feet = crate::cave::chunk_of(bevy_cell(game.feet_world));
    let mut waiting: Vec<_> = game.pending_chunks.iter().copied().collect();
    waiting.sort_unstable_by_key(|chunk| {
        let away = *chunk - feet;
        (away.length_squared(), away.to_array())
    });
    waiting.truncate(limit);
    for chunk in &waiting {
        game.pending_chunks.remove(chunk);
    }
    rebuild_chunks(commands, game, palette, meshes, cave_materials, &waiting);
}

/// Give a rebuilt chunk's rock its places on the atlas.
fn place_rock(
    palette: &mut Palette,
    materials: &mut Assets<CaveMaterial>,
    chunk: IVec3,
    (floor, cut): (f32, Option<f32>),
    built: &mut crate::cave::ChunkMeshes,
) {
    use std::hash::BuildHasher;
    let mut rock: Vec<(u64, Handle<CaveMaterial>, &mut Mesh)> = Vec::new();
    let hasher = bevy::platform::hash::FixedHasher;
    if let Some(mesh) = &mut built.rock {
        rock.push((0, palette.cave_mat.clone(), mesh));
    }
    for (surface, mesh) in &mut built.styled_rock {
        let material = palette.surface_mat(*surface, materials);
        rock.push((hasher.hash_one(*surface), material, mesh));
    }
    for (key, mesh) in &mut built.mixed_rock {
        let material = palette.mixed_mat(*key, materials);
        rock.push((hasher.hash_one(*key), material, mesh));
    }
    let mut pieces: Vec<_> = rock
        .iter_mut()
        .filter_map(|(surface, material, mesh)| {
            Some(crate::cave::atlas::Piece {
                surface: *surface,
                params: &materials.get(&*material)?.extension.params,
                mesh,
            })
        })
        .collect();
    if let Some(atlas) = &mut palette.atlas {
        atlas.place(chunk, floor, cut, &mut pieces);
    }
}

/// Rebuild the cave meshes of changed chunks: rock, crystals and their light.
fn rebuild_chunks(
    commands: &mut Commands,
    game: &mut Game,
    palette: &mut Palette,
    meshes: &mut Assets<Mesh>,
    cave_materials: &mut Assets<CaveMaterial>,
    dirty: &[IVec3],
) {
    // The surface underfoot, where damp and plinths rise from.
    let floor = bevy_cell(game.feet_world).y as f32 - 0.5;
    let cut = game.cave.cut_height();
    game.cave.build_chunks(dirty, |chunk, mut built| {
        if palette.atlas.is_some() {
            place_rock(palette, cave_materials, chunk, (floor, cut), &mut built);
        }
        if let Some(entity) = game.chunks.remove(&chunk) {
            commands.entity(entity).despawn();
        }
        if built.rock.is_none()
            && built.styled_rock.is_empty()
            && built.mixed_rock.is_empty()
            && built.lights.is_empty()
        {
            return;
        }
        let mixed_handles: Vec<(Handle<CaveMaterial>, Mesh)> = built
            .mixed_rock
            .into_iter()
            .map(|(key, mesh)| (palette.mixed_mat(key, cave_materials), mesh))
            .collect();
        let entity = commands
            .spawn((
                lighting::Appearance::Lit,
                Transform::default(),
                Visibility::default(),
            ))
            .with_children(|parent| {
                if let Some(rock) = built.rock {
                    parent.spawn((
                        Mesh3d(meshes.add(rock)),
                        MeshMaterial3d(palette.cave_mat.clone()),
                    ));
                }
                for (surface, mesh) in built.styled_rock {
                    parent.spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(palette.surface_mat(surface, cave_materials)),
                    ));
                }
                for (mat, mesh) in mixed_handles {
                    parent.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat)));
                }
                for (mesh, material) in built.crystals.into_iter().zip(&palette.crystal_mat) {
                    if let Some(mesh) = mesh {
                        parent.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone())));
                    }
                }
                for (at, glow) in built.lights {
                    parent.spawn((
                        crate::render_profile::Glow,
                        PointLight {
                            color: glow.light(),
                            intensity: 9_000.0,
                            range: 4.5,
                            radius: 0.15,
                            ..default()
                        },
                        Transform::from_translation(at),
                    ));
                }
            })
            .id();
        game.chunks.insert(chunk, entity);
    });
}

/// Feet of a creature standing in a cell: on top of the solid cell below.
pub(super) fn stand(at: IVec3) -> Vec3 {
    world(at) - Vec3::Y * 0.5
}

/// Cosmetic floor-grounded position on top of undulating cave floors, staying
/// pinned to `stand(at)` on flat architecture and near doors/stairs.
fn stand_on(cave: &crate::cave::CaveWorld, at: IVec3) -> Vec3 {
    let base = stand(at);
    let floor_cell = bevy_cell(at) - IVec3::Y;
    base + Vec3::Y * cave.floor_y_offset(base.x, base.z, floor_cell)
}

#[allow(clippy::too_many_arguments)]
#[expect(
    clippy::too_many_arguments,
    reason = "actor reconciliation touches scene state, asset caches, and entity queries together"
)]
fn build_actors(
    commands: &mut Commands,
    game: &mut Game,
    palette: &Palette,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    mut generics: Option<&mut creatures::loading::GenericStandIns>,
    view: &View,
    bodies: &mut Query<&mut ActorBody>,
    actor_states: &mut Query<
        (
            &mut Transform,
            &mut Anim,
            &mut creatures::Rig,
            Has<creatures::loading::PendingModel>,
        ),
        With<ActorBody>,
    >,
) {
    // Aggregate illumination once per disclosed body cell, including aliases.
    // Removing the entry below also selects the first appearance for each rig.
    let mut present = HashMap::with_capacity(view.actors.len());
    for actor in &view.actors {
        let lit = present.entry(actor.id).or_insert(true);
        *lit = *lit && lighting::is_lit(view, actor.position);
    }
    let mut fallen = Vec::new();
    let mut parked = Vec::new();
    let view_serial = game.view_serial;
    // The outcome and new picture may commit independently, even in different
    // playback generations. Keep only death cues for currently installed actors.
    for event in &view.events {
        if let Happening::Died(id) = event {
            if game.actors.contains_key(id) {
                game.revealed_deaths.insert(*id);
            }
        }
    }
    let revealed_deaths = &mut game.revealed_deaths;
    game.actors.retain(|id, entity| {
        let keep = present.contains_key(id);
        if !keep {
            let grips = game.hands.remove(entity);
            if revealed_deaths.remove(id) {
                if let Ok(body) = bodies.get(*entity) {
                    commands.entity(body.label).despawn();
                    game.labels.remove(&body.label);
                    commands.entity(body.ring).insert(Visibility::Hidden);
                    if let Some(grips) = grips {
                        for (_, hand) in grips.iter() {
                            commands.entity(hand).insert(FallenGrip);
                        }
                    }
                    if body.appearance.model == tor_client_3d_model::CreatureModel::Centaur
                        && actor_states
                            .get(*entity)
                            .is_ok_and(|(_, _, _, pending)| pending)
                        && body.wearing.held_grips()[0].is_some()
                    {
                        commands.entity(*entity).insert(SuppressLateCosmetic);
                    }
                    commands.entity(*entity).remove::<crate::picking::Pick>();
                    let cell = IVec3::new(
                        body.goal.x.round() as i32,
                        body.goal.z.round() as i32,
                        (body.goal.y + 0.5).round() as i32,
                    );
                    fallen.push(DeadBody {
                        id: *id,
                        entity: *entity,
                        cell,
                        appearance: body.appearance,
                        age: 0.0,
                        holds: false,
                        claimed: false,
                    });
                    return false;
                }
                commands.entity(*entity).try_despawn();
                return false;
            }
            let pending = actor_states
                .get(*entity)
                .is_ok_and(|(_, _, _, pending)| pending);
            if !pending {
                if let Ok(mut body) = bodies.get_mut(*entity) {
                    // Park departing living built rigs in the visual-only dormant pool:
                    // hidden and unpickable so they never leak hidden state, yet
                    // reactivate in O(1) if they return to view or across planes.
                    body.walk = Default::default();
                    commands
                        .entity(*entity)
                        .insert((Visibility::Hidden, creatures::Parked))
                        .remove::<crate::picking::Pick>();
                    commands.entity(body.label).insert(Visibility::Hidden);
                    commands.entity(body.ring).insert(Visibility::Hidden);
                    parked.push((
                        *id,
                        crate::DormantActor {
                            entity: *entity,
                            model: body.appearance.model,
                            grips,
                            last_seen: view_serial,
                        },
                    ));
                    return false;
                }
            }
            if let Ok(body) = bodies.get(*entity) {
                commands.entity(body.label).try_despawn();
                game.labels.remove(&body.label);
            }
            commands.entity(*entity).try_despawn();
        }
        keep
    });
    for (id, dormant) in parked {
        if let Some(old) = game.dormant_actors.insert(id, dormant) {
            if old.entity != dormant.entity {
                if let Ok(body) = bodies.get(old.entity) {
                    commands.entity(body.label).try_despawn();
                    game.labels.remove(&body.label);
                }
                game.hands.remove(&old.entity);
                commands.entity(old.entity).try_despawn();
            }
        }
    }
    game.dying.extend(fallen);
    // Anchor within this individual's disclosed body cells. Do not infer
    // support, gravity, or a floor below what the observer was told.
    let occupied: HashSet<_> = view
        .actors
        .iter()
        .map(|actor| (actor.id, actor.position))
        .collect();

    let snap = game.discontinuous_snap;
    let mut wanted = HashMap::new();
    let mut record_props = |actor: &tor_client_3d_model::Actor, grips: GripJoints| {
        let held = actor.wearing.held_grips();
        for (side, hand) in grips.iter() {
            if let Some(prop) = held[side.index()] {
                wanted.insert(hand, (side, prop));
            }
        }
    };
    for actor in &view.actors {
        // This renderer keeps one representative rig per target. Use the
        // same primary for both newly spawned and already cached entities.
        let Some(fully_lit) = present.remove(&actor.id) else {
            continue;
        };
        let cell = ivec(tor_client_3d_model::body_anchor(actor, &occupied)) + game.offset;
        let goal = if let Some((_, CellLook::StairsUp(surface), _)) = game.cells.get(&cell) {
            stand(cell) + Vec3::Y * library.ascent_height(*surface)
        } else {
            stand_on(&game.cave, cell)
        };
        // A tall body is fully illuminated only when all its disclosed cells
        // are lit. This avoids lighting dark portions from another body cell.
        let lit = if fully_lit {
            lighting::Appearance::Lit
        } else {
            lighting::Appearance::Unlit
        };
        let mut at = goal;
        let mut walk = crate::playback::Walk::default();
        let appearance =
            creatures::BodyAppearance::new(actor.model, actor.appearance_seed, actor.gender)
                .with_livery(actor.wearing.guard_livery);
        let next = creatures::Equipment::disclosed(&actor.wearing);
        let occupied = actor.wearing.held_grips().map(|prop| prop.is_some());
        let mut carried_anim = None;
        let existing = match game.actors.get(&actor.id).copied() {
            Some(entity) => Some((entity, None)),
            None => game
                .dormant_actors
                .remove(&actor.id)
                .map(|dormant| (dormant.entity, Some(dormant.grips))),
        };
        if let Some((entity, dormant_grips)) = existing {
            let from_dormant = dormant_grips.is_some();
            if let Ok(mut body) = bodies.get_mut(entity) {
                let same_body = body.appearance == appearance;
                let previous = creatures::Equipment::disclosed(&body.wearing);
                let was_occupied = body.wearing.held_grips().map(|prop| prop.is_some());
                // A change of occupied palm is a shape change only if the
                // actual model has a different open/closed hand recipe.
                let same_grip_pose = was_occupied == occupied || {
                    let (_, look) = appearance.resolve();
                    look.resolved_grip_pose(was_occupied) == look.resolved_grip_pose(occupied)
                };
                // A pending worker still owns the old recipe. Never patch its stand-in.
                let swapped = same_body
                    && same_grip_pose
                    && previous != next
                    && actor_states.get(entity).is_ok_and(|(_, _, rig, pending)| {
                        !pending && rig.swap_shield(commands, library, meshes, previous, next)
                    });
                if same_body && same_grip_pose && (previous == next || swapped) {
                    if swapped {
                        body.appearance_key = appearance
                            .resolve()
                            .1
                            .equipped(next)
                            .with_grip_occupancy(occupied)
                            .key;
                    }
                    lit.apply(commands, entity);
                    commands.entity(entity).insert(crate::picking::Pick(
                        tor_client_3d_model::Focus::Actor(actor.id),
                    ));
                    if let Some(grips) = dormant_grips {
                        commands
                            .entity(entity)
                            .remove::<creatures::Parked>()
                            .insert(Visibility::Inherited);
                        game.actors.insert(actor.id, entity);
                        if let Some(grips) = grips {
                            game.hands.insert(entity, grips);
                        }
                    }
                    if from_dormant || snap {
                        body.walk = Default::default();
                        if let Ok((mut transform, mut anim, mut rig, _)) =
                            actor_states.get_mut(entity)
                        {
                            transform.translation = goal;
                            anim.snap(goal);
                            rig.reset_presentation();
                        }
                    }
                    if let Some(&grips) = game.hands.get(&entity) {
                        record_props(actor, grips);
                    }
                    body.wearing = actor.wearing;
                    if let Ok((_, mut anim, _, _)) = actor_states.get_mut(entity) {
                        anim.set_flight(actor.airborne, from_dormant || snap);
                    }
                    body.goal = goal;
                    body.own = actor.is_self;
                    if body.name != actor.name || body.hostile != actor.hostile {
                        body.name.clone_from(&actor.name);
                        body.hostile = actor.hostile;
                        commands.entity(body.label).insert((
                            Text::new(if actor.is_self { "" } else { &actor.name }),
                            TextColor(label_color(actor.hostile)),
                        ));
                    }
                    commands
                        .entity(body.ring)
                        .insert(ring_visibility(actor.hostile));
                    continue;
                }
                // The recipe changed, not the actor. Keep its position and
                // disclosed path; contacts and poses belong to the old rig.
                if !from_dormant
                    && !snap
                    && body.own == actor.is_self
                    && (body.goal == goal || body.walk.walking())
                {
                    if let Ok((current, mut anim, _, _)) = actor_states.get_mut(entity) {
                        if same_body {
                            carried_anim = Some(anim.take_for_refit());
                        }
                        at = current.translation;
                        walk = std::mem::take(&mut body.walk);
                    }
                }
                commands.entity(body.label).try_despawn();
                game.labels.remove(&body.label);
            }
            commands.entity(entity).try_despawn();
            game.hands.remove(&entity);
        }
        let (individual, look) = appearance.resolve();
        let look = look.equipped(next).with_grip_occupancy(occupied);
        let name = if actor.is_self {
            String::new()
        } else {
            actor.name.clone()
        };
        let label = commands
            .spawn((
                Label,
                Text::new(name.clone()),
                TextLayout::no_wrap(),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(label_color(actor.hostile)),
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                Visibility::Hidden,
            ))
            .id();
        game.labels.insert(label);
        let ring = commands
            .spawn((
                GroundDecoration,
                Mesh3d(palette.ring.clone()),
                MeshMaterial3d(palette.hostile_ring.clone()),
                Transform::from_xyz(0.0, 0.03, 0.0)
                    .with_scale(Vec3::splat((look.scale * 1.5).max(0.8))),
                ring_visibility(actor.hostile),
            ))
            .id();
        let entity = commands
            .spawn((
                lit,
                ActorBody {
                    appearance,
                    appearance_key: look.key.clone(),
                    wearing: actor.wearing,
                    hostile: actor.hostile,
                    goal,
                    walk,
                    own: actor.is_self,
                    label,
                    ring,
                    name: actor.name.clone(),
                    height: look.height(),
                },
                {
                    let fresh = carried_anim.is_none();
                    let mut anim = carried_anim.unwrap_or_else(|| Anim::new(individual, at));
                    anim.set_flight(actor.airborne, fresh || snap);
                    anim
                },
                Transform::from_translation(at),
                Visibility::default(),
            ))
            .add_child(ring)
            .id();
        let rig = creatures::loading::request_with_generics(
            commands,
            library,
            meshes,
            generics.as_deref_mut(),
            entity,
            actor.model,
            &look,
        );
        if let Some(grips) = GripJoints::from_rig(&rig) {
            game.hands.insert(entity, grips);
            record_props(actor, grips);
        }
        commands.entity(entity).insert((
            rig,
            crate::picking::Pick(tor_client_3d_model::Focus::Actor(actor.id)),
        ));
        game.actors.insert(actor.id, entity);
    }
    update_held(commands, game, library, meshes, wanted);
    game.discontinuous_snap = false;
}

/// Maximum parked individual rigs retained in the dormant pool.
const DORMANT_ACTOR_LIMIT: usize = 16;
/// Views of absence before an off-palette dormant rig becomes eligible for
/// background eviction even when under `DORMANT_ACTOR_LIMIT`.
const DORMANT_OFF_PALETTE_TTL: u64 = 120;
/// Cap despawns per frame so eviction never causes a frame spike.
const DORMANT_EVICT_PER_FRAME: usize = 2;

/// Amortized off-critical-path eviction for parked dormant actor rigs.
pub(super) fn evict_dormant(
    mut commands: Commands,
    mut game: ResMut<Game>,
    bodies: Query<&ActorBody>,
    loading: Option<Res<creatures::loading::ModelLoading>>,
    generics: Option<Res<creatures::loading::GenericStandIns>>,
) {
    if game.dormant_actors.is_empty() || loading.is_some_and(|l| l.busy()) {
        return;
    }
    let now = game.view_serial;
    for _ in 0..DORMANT_EVICT_PER_FRAME {
        let over_limit = game.dormant_actors.len() > DORMANT_ACTOR_LIMIT;
        let off_palette = |model| generics.as_ref().is_some_and(|g| !g.in_palette(model));
        let victim = game
            .dormant_actors
            .iter()
            .filter(|(_, d)| {
                off_palette(d.model)
                    && (over_limit || now.saturating_sub(d.last_seen) >= DORMANT_OFF_PALETTE_TTL)
            })
            .min_by_key(|(_, d)| d.last_seen)
            .map(|(id, _)| *id)
            .or_else(|| {
                over_limit.then(|| {
                    game.dormant_actors
                        .iter()
                        .min_by_key(|(_, d)| d.last_seen)
                        .map(|(id, _)| *id)
                })?
            });
        let Some(id) = victim else {
            break;
        };
        if let Some(dormant) = game.dormant_actors.remove(&id) {
            if let Ok(body) = bodies.get(dormant.entity) {
                commands.entity(body.label).try_despawn();
                game.labels.remove(&body.label);
            }
            game.hands.remove(&dormant.entity);
            commands.entity(dormant.entity).try_despawn();
        }
    }
}

fn plan_events(view: &View, offset: IVec3) -> Vec<presentation::Event> {
    view.events
        .iter()
        .map(|fact| presentation::Event {
            release: presentation::release_for(fact, offset),
            fact: place_effect(fact.clone(), offset),
        })
        .collect()
}

#[cfg(test)]
fn presentation_events(events: &[Happening], offset: IVec3) -> Vec<Happening> {
    events
        .iter()
        .cloned()
        .map(|event| place_effect(event, offset))
        .collect()
}

/// Capture the presentation translation with the event, before a later observation
/// moves its coordinate frame. Segment boundaries and event-time semantics stay intact.
fn place_effect(mut event: Happening, offset: IVec3) -> Happening {
    if let Happening::Effect {
        segments, source, ..
    } = &mut event
    {
        for point in segments
            .iter_mut()
            .flatten()
            .chain(source.iter_mut().map(|source| &mut source.origin))
        {
            let at = ivec(*point) + offset;
            *point = Position {
                x: at.x,
                y: at.y,
                z: at.z,
            };
        }
    }
    event
}

/// Act out what the server said happened: the caster's move, its effect, and
/// the target's flinch or sidestep when the blow lands.
pub(super) fn react(
    mut commands: Commands,
    mut game: ResMut<Game>,
    mut library: ResMut<PropLibrary>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut bodies: Query<(&ActorBody, &mut Anim)>,
) {
    let pending = std::mem::take(&mut game.pending);
    let authoritative: HashSet<_> = pending
        .iter()
        .filter_map(|event| match &event.fact {
            Happening::Effect {
                caster,
                ability: Some(ability),
                ..
            } => Some((*caster, ability.id.clone())),
            _ => None,
        })
        .collect();
    // When each caster's blow lands within the batch: a disclosed missile
    // leaves the hand then, not when the wind-up starts.
    let leads: HashMap<_, _> = pending
        .iter()
        .filter_map(|event| match &event.fact {
            Happening::Ability {
                caster, id, strike, ..
            } if !presentation::is_projectile_ability(id) => {
                let action = Move::for_ability(id, *strike);
                Some(((*caster, id.clone()), action.duration() * action.impact()))
            }
            _ => None,
        })
        .collect();
    let mut flights = HashMap::new();
    let mut arrivals = HashMap::new();
    let find = |game: &Game, id: Option<ActorTarget>| {
        id.and_then(|id| {
            game.actors
                .get(&id)
                .copied()
                .or_else(|| game.dying.iter().find(|d| d.id == id).map(|d| d.entity))
        })
    };
    let mut released = HashSet::new();
    for event in pending {
        match event.fact {
            Happening::Effect {
                caster,
                ability,
                timing,
                presentation,
                object_model,
                delivery,
                cue,
                segments,
                ..
            } => {
                let projectile = ability.as_ref().is_some_and(|ability| {
                    delivery == tor_protocol::EffectDelivery::Projectile
                        && presentation::is_projectile_ability(&ability.id)
                });
                let key = ability.map(|ability| (caster, ability.id));
                let launch = if projectile {
                    // This committed release owns the body gesture, even if no
                    // matching combat Ability event exists (a shot into a wall).
                    if let Some(release) = event.release {
                        if !released.contains(&release.actor) {
                            if let Some(entity) = game.actors.get(&release.actor).copied() {
                                if let Ok((body, mut anim)) = bodies.get_mut(entity) {
                                    if anim.dead.is_none()
                                        && release
                                            .still_matches(body_cell(body.goal), &body.wearing)
                                    {
                                        released.insert(release.actor);
                                        anim.act_facing(release.motion, release.facing);
                                    }
                                }
                            }
                        }
                        // The scheduler admitted this lead with the immutable
                        // picture. If the body later disappears or changes its
                        // grip, omit only the gesture, not the planned timing.
                        release.lead()
                    } else {
                        0.0
                    }
                } else {
                    key.as_ref()
                        .and_then(|key| leads.get(key))
                        .copied()
                        .unwrap_or(0.0)
                };
                let points: Vec<Vec<Vec3>> = segments
                    .iter()
                    .map(|segment| {
                        segment
                            .iter()
                            .map(|point| stand(ivec(*point)) + Vec3::Y * 0.55)
                            .collect()
                    })
                    .collect();
                creatures::stage_authoritative(
                    &mut commands,
                    &mut library,
                    &mut meshes,
                    timing,
                    &presentation,
                    object_model,
                    delivery,
                    cue,
                    &points,
                    std::time::Duration::from_secs_f32(launch),
                );
                // Anyone standing on a disclosed cell of this flight is struck
                // when it arrives there; a later hurt or death waits for it.
                let mut legs = tor_client_3d_model::playback::flight_legs(
                    &segments,
                    creatures::MISSILE_CELLS_PER_SECOND,
                );
                if !creatures::is_authoritative_missile(delivery, presentation.form) {
                    // Stationary effects keep their existing timing; only
                    // missile fragments schedule a delayed point fade.
                    legs.retain(|leg| !leg.is_point());
                }
                if projectile {
                    let travel = legs.last().map_or(0.0, |leg| leg.delay + leg.duration);
                    game.playback.reserve_flight(f64::from(launch) + travel);
                }
                let struck: Vec<_> = game
                    .actors
                    .iter()
                    .filter_map(|(id, entity)| {
                        let goal = bodies.get(*entity).ok()?.0.goal;
                        let travel = tor_client_3d_model::playback::arrival(
                            &segments,
                            &legs,
                            body_cell(goal),
                        )?;
                        Some((*id, f64::from(launch) + travel))
                    })
                    .collect();
                for (id, delay) in struck {
                    game.playback.strike_at(id, delay);
                }
                if let Some(key) = key {
                    flights.insert(key, (segments, legs, launch));
                }
            }
            Happening::Hurt(id) => {
                let delay = arrivals
                    .get(&id)
                    .copied()
                    .unwrap_or_else(|| game.playback.until_struck(id));
                if let Some(entity) = find(&game, Some(id)) {
                    if let Ok((body, mut anim)) = bodies.get_mut(entity) {
                        anim.hit(delay);
                        if body.own {
                            game.schedule_hurt(delay);
                        }
                    }
                }
            }
            Happening::Died(id) => {
                // Prefer the applied ability's arrival, as for Hurt. A later
                // flight through this cell alone can only provide a fallback.
                let delay = arrivals
                    .get(&id)
                    .copied()
                    .unwrap_or_else(|| game.playback.until_struck(id));
                if let Some(entity) = find(&game, Some(id)) {
                    if let Ok((body, mut anim)) = bodies.get_mut(entity) {
                        if anim.die(true, delay) {
                            anim.target_yaw = Some(lying_yaw(&game, body.goal));
                        }
                    }
                }
            }
            Happening::Ability {
                caster,
                target,
                id,
                name: _,
                outcome,
                strike,
            } => {
                let (Some(caster_entity), target_entity) =
                    (find(&game, caster), find(&game, target))
                else {
                    continue;
                };
                let self_targeted = caster.is_some() && caster == target;
                let Ok((caster_body, _)) = bodies.get(caster_entity) else {
                    continue;
                };
                let armed = caster_body.wearing.weapons.iter().any(Option::is_some);
                let action =
                    Move::for_ability(&id, strike).for_body(caster_body.appearance.model, armed);
                let from = (caster_body.goal, caster_body.height);
                let to = target_entity
                    .filter(|_| !self_targeted)
                    .and_then(|e| bodies.get(e).ok())
                    .map(|(b, _)| (b.goal, b.height));
                if !presentation::is_projectile_ability(&id) {
                    if let Ok((_, mut anim)) = bodies.get_mut(caster_entity) {
                        let facing = to.and_then(|(at, _)| {
                            let d = at - from.0;
                            (d.length_squared() > 0.01).then(|| d.x.atan2(d.z))
                        });
                        anim.act_facing(action, facing);
                    }
                }
                let reaction =
                    if let Some((segments, legs, launch)) = flights.get(&(caster, id.clone())) {
                        // Authoritative geometry wins over canned endpoint-only visuals.
                        // The target reacts when the flight reaches its disclosed cell,
                        // or at launch when its cell was not part of the disclosure.
                        let cell = to.map(|(at, _)| body_cell(at));
                        let travel = cell
                            .and_then(|cell| {
                                tor_client_3d_model::playback::arrival(segments, legs, cell)
                            })
                            .unwrap_or(0.0);
                        Some(*launch + travel as f32)
                    } else if presentation::is_projectile_ability(&id)
                        || matches!(action, Move::Breath(_))
                        || authoritative.contains(&(caster, id))
                    {
                        // Breath never falls back, even when its path was not disclosed.
                        None
                    } else {
                        creatures::stage(
                            &mut commands,
                            &mut library,
                            &mut meshes,
                            action,
                            (caster_entity, from.0, from.1),
                            to,
                            outcome == tor_protocol::AbilityOutcome::Applied,
                        )
                    };
                if let (Some(delay), Some(target_entity)) =
                    (reaction, target_entity.filter(|_| !self_targeted))
                {
                    if let Ok((_, mut anim)) = bodies.get_mut(target_entity) {
                        match outcome {
                            // A failed spiritual attack isn't a physical evade.
                            // Its caster animation and visual cue still play.
                            tor_protocol::AbilityOutcome::Miss
                                if !matches!(action, Move::Gaze | Move::Fear) =>
                            {
                                anim.miss(delay);
                            }
                            tor_protocol::AbilityOutcome::Applied => {
                                if let Some(id) = target {
                                    arrivals.insert(id, delay);
                                }
                            }
                            tor_protocol::AbilityOutcome::Miss
                            | tor_protocol::AbilityOutcome::Unaffected => {}
                        }
                    }
                }
            }
        }
    }
}

/// The world cell a body stands on: the inverse of [`stand`].
fn body_cell(goal: Vec3) -> Position {
    Position {
        x: goal.x.round() as i32,
        y: goal.z.round() as i32,
        z: (goal.y + 0.5).round() as i32,
    }
}

/// Which way a body lying in a cell should point so it stays out of the
/// rock: along whichever axis has open cells on both sides. Its length runs
/// along the rig's x axis once it has fallen.
fn lying_yaw(game: &Game, at: Vec3) -> f32 {
    let cell = IVec3::new(
        at.x.round() as i32,
        at.z.round() as i32,
        (at.y + 0.5).round() as i32,
    );
    let rock = |d: IVec3| {
        [d, -d]
            .iter()
            .filter(|d| game.cave.solids.contains_key(&bevy_cell(cell + **d)))
            .count()
    };
    if rock(IVec3::X) <= rock(IVec3::Y) {
        0.0
    } else {
        std::f32::consts::FRAC_PI_2
    }
}

/// Undropped bodies settle before fading. A disclosed corpse instead keeps
/// the fallen rig as its persistent, selectable item presentation.
const CORPSE_FADE_SECS: f32 = 2.5;
const FADE_STEPS: f32 = 20.0;

pub(super) fn tend_the_dead(
    mut commands: Commands,
    time: Res<Time>,
    mut game: ResMut<Game>,
    animations: Query<(&Anim, Has<creatures::Rig>)>,
    fading: Query<&lighting::CorpseOpacity>,
    pace: Option<Res<crate::playback::Pace>>,
) {
    let dt = crate::playback::Pace::of(pace, time.delta_secs());
    game.dying.retain_mut(|body| {
        let (linger, settled) = match animations.get(body.entity) {
            Ok((anim, true)) => (
                anim.death_linger(),
                anim.dead.is_none_or(|phase| phase >= 1.0),
            ),
            // Without an active pose, keep a finite elapsed-time deadline.
            Ok((anim, false)) => (anim.death_linger(), true),
            Err(_) => (2.0, true),
        };
        if body.holds {
            body.claimed = true;
            if fading.contains(body.entity) {
                commands
                    .entity(body.entity)
                    .remove::<lighting::CorpseOpacity>();
            }
        }
        if !settled {
            // Wait for the actual pose before spending time on the dissolve.
            body.age = (body.age + dt).min(linger);
            return true;
        }
        body.age += dt;
        if body.holds || body.age <= linger {
            return true;
        }
        let progress = (body.age - linger) / CORPSE_FADE_SECS;
        if body.claimed || progress >= 1.0 {
            commands.entity(body.entity).despawn();
            return false;
        }
        // Every step rewrites each material the body wears.
        let step = (progress * FADE_STEPS - 1e-3).ceil().max(1.0);
        let opacity = 1.0 - step / FADE_STEPS;
        if fading
            .get(body.entity)
            .is_ok_and(|shown| shown.0 == opacity)
        {
            return true;
        }
        commands
            .entity(body.entity)
            .insert(lighting::CorpseOpacity(opacity));
        true
    });
}

fn label_color(hostile: bool) -> Color {
    if hostile {
        Color::srgb(1.0, 0.55, 0.5)
    } else {
        Color::srgb(0.85, 0.85, 0.8)
    }
}

fn ring_visibility(hostile: bool) -> Visibility {
    if hostile {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// Items are drawn larger than life so they read clearly at play distance.
const ITEM_SCALE: f32 = 1.12;

/// Presentation sizes are per disclosed category, never per rarity or true identity.
/// Tiny shapes (especially arrows, darts, rings, coins) get enough pixels at play
/// distance to remain unmistakable on the dungeon floor.
pub(crate) fn ground_item_scale(kind: ItemModel) -> f32 {
    match kind {
        ItemModel::Arrow | ItemModel::Dart => 1.55,
        ItemModel::Coins => 1.22,
        ItemModel::Ring => 1.35,
        ItemModel::Scroll => 1.32,
        ItemModel::Potion | ItemModel::Gem | ItemModel::Amulet => 1.32,
        _ => ITEM_SCALE,
    }
}

/// Lay each item on the floor as its model, with a glint so it reads in the
/// dark. Several in one cell gather around its middle.
/// Stable slots keep small groups separately targetable without changing cell ownership.
pub(crate) fn ground_item_spread(index: u32, count: u32) -> Vec3 {
    match count {
        0 | 1 => Vec3::ZERO,
        2 => Vec3::new(if index == 0 { -0.23 } else { 0.23 }, 0.0, 0.0),
        3 | 4 => {
            let slots = [(-0.23, -0.23), (0.23, -0.23), (-0.23, 0.23), (0.23, 0.23)];
            let (x, z) = slots[index.min(3) as usize];
            Vec3::new(x, 0.0, z)
        }
        _ if index == 0 => Vec3::ZERO,
        _ => {
            let a = index as f32 * 2.4;
            Vec3::new(a.cos(), 0.0, a.sin()) * 0.27
        }
    }
}

/// What one ground model stands for, across views.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum GroundKey {
    Item(tor_protocol::ItemTarget),
    Pile(IVec3),
}

/// Everything a ground model was built from.
#[derive(Clone, Debug, PartialEq)]
struct GroundLook {
    kinds: Vec<(ItemModel, ItemSurface)>,
    position: Vec3,
}

pub(super) struct GroundModel {
    entity: Entity,
    look: GroundLook,
}

/// Reuse the model already lying there when nothing about it changed.
fn keep_or_spawn(
    commands: &mut Commands,
    lying: &mut HashMap<GroundKey, GroundModel>,
    key: GroundKey,
    look: GroundLook,
    spawn: impl FnOnce(&mut Commands) -> Entity,
) -> GroundModel {
    if let Some(old) = lying.remove(&key) {
        if old.look == look {
            return old;
        }
        commands.entity(old.entity).despawn();
    }
    GroundModel {
        entity: spawn(commands),
        look,
    }
}

fn build_items(
    commands: &mut Commands,
    game: &mut Game,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    view: &View,
) {
    // Loose items rarely change between two turns. Keep the model of each one
    // that still lies as it did, and build only what is new.
    game.items.clear();
    let mut lying = std::mem::take(&mut game.ground);
    for body in &mut game.dying {
        body.holds = false;
        // Keep dying/fallen bodies shaded by their cell's actual visibility instead of
        // forcing `Undisclosed` (which turns the corpse solid charcoal black). `Snuffed`
        // still extinguishes any carried point lights.
        let local_cell = body.cell - game.offset;
        let lit = lighting::disclosed(
            view,
            Position {
                x: local_cell.x,
                y: local_cell.y,
                z: local_cell.z,
            },
        );
        lit.apply(commands, body.entity);
        commands
            .entity(body.entity)
            .remove::<crate::picking::Pick>();
    }
    // Corpses stay where they lie: keep the ones still seen in place.
    let mut seen_corpses = HashSet::new();
    let mut per_cell: HashMap<IVec3, u32> = HashMap::new();
    let glint = library.glint(meshes);
    let mut items: Vec<_> = view.items.iter().collect();
    items.sort_by_key(|item| item.id);
    let mut kinds_by_cell: HashMap<IVec3, Vec<(ItemModel, ItemSurface)>> = HashMap::new();
    for item in &items {
        if item.model != ItemModel::Corpse {
            kinds_by_cell
                .entry(ivec(item.position) + game.offset)
                .or_default()
                .push((item.model, item.surface));
        }
    }
    let mut piled = HashSet::new();
    for item in items {
        let at = ivec(item.position) + game.offset;
        let lit = lighting::disclosed(view, item.position);
        let count = per_cell.entry(at).or_insert(0);
        let index = *count;
        if item.model != ItemModel::Corpse {
            *count += 1;
        }
        let key = hash(&item.id.to_string());
        let angle = (key % 6283) as f32 / 1000.0;
        let spread = ground_item_spread(
            index,
            kinds_by_cell.get(&at).map_or(0, |kinds| kinds.len() as u32),
        );
        if item.model == ItemModel::Corpse {
            let appearance = creatures::BodyAppearance::new(
                item.corpse_model,
                item.corpse_seed,
                item.corpse_gender,
            )
            .with_livery(match item.surface {
                ItemSurface::Uniform(mark) => Some(mark),
                _ => None,
            });
            if let Some(body) = game.dying.iter_mut().find(|d| {
                !d.holds && d.cell == at && appearance.seed.is_some() && d.appearance == appearance
            }) {
                body.holds = true;
                lit.apply(commands, body.entity);
                commands.entity(body.entity).insert(crate::picking::Pick(
                    tor_client_3d_model::Focus::Item(item.id),
                ));
                continue;
            }
            seen_corpses.insert(item.id);
            if let Some(body) = game
                .corpses
                .get(&item.id)
                .filter(|body| body.matches(at, appearance))
            {
                lit.apply(commands, body.entity);
                continue;
            }
            if let Some(old) = game.corpses.remove(&item.id) {
                commands.entity(old.entity).despawn();
            }
            let grounded = stand_on(&game.cave, at);
            let entity = creatures::corpse::request_corpse(
                commands,
                library,
                meshes,
                appearance,
                grounded,
                lying_yaw(game, grounded),
            );
            commands.entity(entity).insert((
                lit,
                crate::picking::Pick(tor_client_3d_model::Focus::Item(item.id)),
            ));
            commands.entity(entity).with_children(|parent| {
                parent
                    .spawn((
                        Glint { phase: angle },
                        Transform::from_xyz(0.0, 0.45, 0.0),
                        Visibility::default(),
                    ))
                    .with_children(|g| glint.attach(g));
            });
            game.corpses.insert(
                item.id,
                CachedCorpse {
                    entity,
                    cell: at,
                    appearance,
                },
            );
            continue;
        }
        let pile_kinds = &kinds_by_cell[&at];
        if pile_kinds.len() > crate::pile_picker::SMALL_PILE_LIMIT {
            if piled.insert(at) {
                let look = GroundLook {
                    kinds: pile_representatives(pile_kinds),
                    position: stand_on(&game.cave, at),
                };
                let entity = keep_or_spawn(commands, &mut lying, GroundKey::Pile(at), look, |c| {
                    spawn_ground_pile(c, library, meshes, pile_kinds, stand_on(&game.cave, at))
                });
                lit.apply(commands, entity.entity);
                // A pile's cell is named in the observer's frame, which moves.
                commands.entity(entity.entity).insert(crate::picking::Pick(
                    tor_client_3d_model::Focus::Cell(item.position),
                ));
                game.items.push(entity.entity);
                game.ground.insert(GroundKey::Pile(at), entity);
            }
            continue;
        }
        let position = stand_on(&game.cave, at) + spread;
        let look = GroundLook {
            kinds: vec![(item.model, item.surface)],
            position,
        };
        let key = GroundKey::Item(item.id);
        let entity = keep_or_spawn(commands, &mut lying, key, look, |c| {
            let entity = spawn_ground_item(
                c,
                library,
                meshes,
                item.model,
                item.surface,
                position,
                angle,
            );
            c.entity(entity)
                .insert(crate::picking::Pick(tor_client_3d_model::Focus::Item(
                    item.id,
                )));
            entity
        });
        lit.apply(commands, entity.entity);
        game.items.push(entity.entity);
        game.ground.insert(key, entity);
    }
    for (_, gone) in lying {
        commands.entity(gone.entity).despawn();
    }
    prune_corpses(commands, game, &seen_corpses);
}

fn pile_representatives(kinds: &[(ItemModel, ItemSurface)]) -> Vec<(ItemModel, ItemSurface)> {
    let mut unique = kinds.to_vec();
    unique.sort_by_key(|kind| format!("{kind:?}"));
    unique.dedup();
    unique.truncate(3);
    unique
}

/// One compact cell silhouette for large groups. Representatives are selected
/// only from disclosed categories; their scale is presentation, not quantity.
pub(crate) fn spawn_ground_pile(
    commands: &mut Commands,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    kinds: &[(ItemModel, ItemSurface)],
    position: Vec3,
) -> Entity {
    let root = commands
        .spawn((Transform::from_translation(position), Visibility::default()))
        .id();
    let representatives = pile_representatives(kinds);
    let offsets = [
        Vec3::new(-0.16, 0.025, -0.10),
        Vec3::new(0.15, 0.045, -0.01),
        Vec3::new(-0.01, 0.065, 0.16),
    ];
    for (index, (kind, surface)) in representatives.into_iter().enumerate() {
        let item = spawn_ground_item_inner(
            commands,
            library,
            meshes,
            (kind, surface),
            offsets[index],
            index as f32 * 2.1,
            false,
        );
        // Compress only representative large objects; actual individual weapons keep size.
        let factor = match kind {
            ItemModel::Coins
            | ItemModel::Ring
            | ItemModel::Scroll
            | ItemModel::Potion
            | ItemModel::Gem => 0.85,
            _ => 0.45,
        };
        commands.entity(item).insert(
            Transform::from_translation(offsets[index])
                .with_rotation(Quat::from_rotation_y(index as f32 * 2.1))
                .with_scale(Vec3::splat(ground_item_scale(kind) * factor)),
        );
        commands.entity(root).add_child(item);
    }
    root
}

/// Shared ground presentation used by disclosed gameplay and offline review.
/// Callers own disclosure, illumination and picking; this function owns geometry.
pub(crate) fn spawn_ground_item(
    commands: &mut Commands,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    kind: ItemModel,
    surface: ItemSurface,
    position: Vec3,
    yaw: f32,
) -> Entity {
    spawn_ground_item_inner(
        commands,
        library,
        meshes,
        (kind, surface),
        position,
        yaw,
        true,
    )
}

fn spawn_ground_item_inner(
    commands: &mut Commands,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    (kind, surface): (ItemModel, ItemSurface),
    position: Vec3,
    yaw: f32,
    highlight: bool,
) -> Entity {
    let model = library.ground_item_surface(kind, surface, meshes);
    let glint = library.glint(meshes);
    commands
        .spawn((
            Transform::from_translation(position)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::splat(ground_item_scale(kind))),
            Visibility::default(),
        ))
        .with_children(|parent| {
            model.attach(parent);
            if highlight {
                parent
                    .spawn((
                        Glint { phase: yaw },
                        Transform::from_xyz(0.0, 0.32, 0.0),
                        Visibility::default(),
                    ))
                    .with_children(|g| {
                        g.spawn((
                            Transform::from_scale(Vec3::splat(0.5)),
                            Visibility::default(),
                        ))
                        .with_children(|tiny| glint.attach(tiny));
                    });
            }
        })
        .id()
}

/// Bright, readable figures and usable objects take priority over darkness.
/// A warm key sculpts forms; generous cool fill opens their shadow faces while
/// the backdrop palette, set design and local light contrast carry the mood.
pub(crate) fn studio_lights(commands: &mut Commands) {
    studio_lights_with_cascades(
        commands,
        crate::render_profile::RenderProfile::full().cascades,
    );
}

/// Where a studio light stands while the camera faces north.
#[derive(Component)]
pub(super) struct StudioLight(Vec3);

/// Keep the figures lit for the camera as it turns around them. Without this,
/// a view from the far side sees only faces turned away from every light. A
/// light that casts mapped shadows stays put, or its shadows would swing.
pub(super) fn turn_studio_lights(
    rig: Res<CameraRig>,
    mut turned: Local<Option<f32>>,
    mut lights: Query<(&StudioLight, &DirectionalLight, &mut Transform)>,
) {
    if turned.is_some_and(|yaw| (yaw - rig.yaw).abs() < 0.002) || lights.is_empty() {
        return;
    }
    *turned = Some(rig.yaw);
    let turn = Quat::from_rotation_y(-rig.yaw);
    for (light, directional, mut transform) in &mut lights {
        if !directional.shadow_maps_enabled {
            *transform =
                Transform::from_translation(turn * light.0).looking_at(Vec3::ZERO, Vec3::Y);
        }
    }
}

pub(super) fn studio_lights_with_cascades(commands: &mut Commands, num_cascades: usize) {
    for (color, lux, from, shadows) in [
        (
            Color::srgb(1.0, 0.94, 0.86),
            2600.0,
            Vec3::new(-6.0, 10.0, 6.0),
            true,
        ),
        (
            Color::srgb(0.72, 0.84, 1.0),
            1050.0,
            Vec3::new(9.0, 4.0, 2.0),
            false,
        ),
        (
            Color::srgb(0.7, 0.82, 1.0),
            700.0,
            Vec3::new(1.0, 5.0, -9.0),
            false,
        ),
    ] {
        let mut light = commands.spawn((
            StudioLight(from),
            DirectionalLight {
                color,
                illuminance: lux,
                shadow_maps_enabled: shadows,
                ..default()
            },
            Transform::from_translation(from).looking_at(Vec3::ZERO, Vec3::Y),
        ));
        if shadows {
            // Spend shadow resolution on the playable room and cast, rather
            // than the engine's 150-unit outdoor default range.
            light.insert(
                bevy::light::CascadeShadowConfigBuilder {
                    num_cascades,
                    first_cascade_far_bound: 12.0,
                    maximum_distance: 48.0,
                    ..default()
                }
                .build(),
            );
        }
    }
}

/// Clear corpses no longer seen, after a view's items are laid out.
fn prune_corpses(
    commands: &mut Commands,
    game: &mut Game,
    seen: &HashSet<tor_protocol::ItemTarget>,
) {
    game.corpses.retain(|id, body| {
        let keep = seen.contains(id);
        if !keep {
            commands.entity(body.entity).despawn();
        }
        keep
    });
}

/// A worker may finish between views. Only the replaced rig's grips need attention.
/// Its old descendants have already been removed with the stand-in.
pub(super) fn install_grips(
    In((entity, grips)): In<(Entity, GripJoints)>,
    mut commands: Commands,
    mut game: ResMut<Game>,
    mut library: ResMut<PropLibrary>,
    mut meshes: ResMut<Assets<Mesh>>,
    bodies: Query<(&ActorBody, Option<&crate::picking::Pick>)>,
    suppressed: Query<&creatures::Rig, With<SuppressLateCosmetic>>,
) {
    if let Ok(rig) = suppressed.get(entity) {
        if let Some(cosmetic) = rig.joint(J::CentaurSpear) {
            commands.entity(cosmetic).insert(Visibility::Hidden);
            if let Some(hand) = grips.right() {
                commands.entity(hand).insert(FallenGrip);
            }
        }
        commands.entity(entity).remove::<SuppressLateCosmetic>();
        return;
    }
    let Ok((body, pick)) = bodies.get(entity) else {
        // Standalone rigs can be registered without a scene body or pick.
        if game.actors.values().any(|&e| e == entity) {
            game.hands.insert(entity, grips);
        }
        return;
    };
    let Some(tor_client_3d_model::Focus::Actor(id)) = pick.map(|pick| &pick.0) else {
        return;
    };
    if game.actors.get(id) != Some(&entity) {
        return;
    }
    if let Some(old) = game.hands.insert(entity, grips) {
        for (_, hand) in old.iter() {
            game.held.remove(&hand);
        }
    }
    let held = body.wearing.held_grips();
    for (side, hand) in grips.iter() {
        if let Some((kind, surface)) = held[side.index()] {
            let prop = spawn_held_item(
                &mut commands,
                &mut library,
                &mut meshes,
                hand,
                side,
                kind,
                surface,
            );
            game.held.insert(hand, ((kind, surface), prop));
        }
    }
}

fn update_held(
    commands: &mut Commands,
    game: &mut Game,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    wanted: HashMap<Entity, (creatures::GripSide, (ItemModel, ItemSurface))>,
) {
    game.held.retain(|hand, (kind, model)| {
        let keep = wanted.get(hand).is_some_and(|(_, visual)| visual == kind);
        if !keep {
            commands.entity(*model).try_despawn();
        }
        keep
    });
    for (hand, (side, kind)) in wanted {
        game.held.entry(hand).or_insert_with(|| {
            let held = spawn_held_item(commands, library, meshes, hand, side, kind.0, kind.1);
            (kind, held)
        });
    }
}

/// A Centaur's authored spear is part of its cosmetic look, not evidence of
/// equipment. Its grip must never show both that spear and a disclosed item.
pub(crate) fn prefer_disclosed_weapon(
    mut spears: Query<
        (&ChildOf, Ref<Transform>, &mut Visibility),
        With<creatures::AuthoredCentaurSpear>,
    >,
    grips: Query<Ref<Children>, Without<FallenGrip>>,
    mut held: Query<(&HeldItemProp, &mut Transform), Without<creatures::AuthoredCentaurSpear>>,
) {
    for (grip, motion, mut visibility) in &mut spears {
        let Ok(children) = grips.get(grip.parent()) else {
            continue;
        };
        if !children.is_changed() && !motion.is_changed() {
            continue;
        }
        let Some(child) = children.iter().find(|&child| held.contains(child)) else {
            visibility.set_if_neq(Visibility::Inherited);
            continue;
        };
        visibility.set_if_neq(Visibility::Hidden);
        // The animated cosmetic and its replacement are siblings. Compose
        // from the model's rest transform so corrections never accumulate.
        // Other items keep their own pose and only follow the hand.
        if let Ok((prop, mut transform)) = held.get_mut(child) {
            if prop.0 == ItemModel::Spear {
                transform.set_if_neq(*motion * crate::props::held_transform(prop.0));
            }
        }
    }
}

/// A pending rig can outlive the disclosure that hid its cosmetic.
#[derive(Component)]
pub(super) struct SuppressLateCosmetic;

/// Freeze the cosmetic grip on the retained body. Actual equipment still
/// leaves the hand normally and is only shown on the floor if disclosed.
#[derive(Component)]
pub(crate) struct FallenGrip;

#[derive(Component)]
pub(crate) struct HeldItemProp(pub(crate) ItemModel);

/// Shared attachment for disclosed equipped props and bounded review fixtures.
pub(crate) fn spawn_held_item(
    commands: &mut Commands,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    hand: Entity,
    side: creatures::GripSide,
    kind: ItemModel,
    surface: ItemSurface,
) -> Entity {
    let model = library.item_surface(kind, surface, meshes);
    let held = commands
        .spawn((
            crate::props::held_transform_for(kind, side),
            Visibility::default(),
            HeldItemProp(kind),
        ))
        .with_children(|parent| model.attach(parent))
        .id();
    commands.entity(hand).add_child(held);
    held
}

pub(super) fn animate_props(
    time: Res<Time>,
    mut glints: Query<(&Glint, &mut Transform), Without<DoorLeaf>>,
    mut leaves: Query<(&DoorLeaf, &mut Transform), Without<Glint>>,
) {
    let t = time.elapsed_secs();
    for (glint, mut transform) in &mut glints {
        let twinkle = ((t * 1.7 + glint.phase).sin() * 0.5 + 0.5).powi(6);
        transform.scale = Vec3::splat(0.25 + 0.9 * twinkle);
        transform.rotation =
            Quat::from_rotation_y(t * 0.9 + glint.phase) * Quat::from_rotation_z(0.6);
        transform.translation.y = 0.3 + (t * 1.3 + glint.phase).sin() * 0.03;
    }
    let smooth = 1.0 - (-time.delta_secs() * 6.0).exp();
    for (leaf, mut transform) in &mut leaves {
        transform.rotation = transform.rotation.slerp(leaf_rotation(leaf.open), smooth);
    }
}

#[cfg(test)]
mod residency_tests {
    use super::*;
    use bevy::ecs::system::SystemState;
    use tor_client_3d_model::{Actor, CreatureModel, Wearing};
    use tor_protocol::{ActorTarget, CellView, Position};

    fn actor(id: u8, model: CreatureModel, pos: Position, is_self: bool) -> Actor {
        Actor {
            airborne: false,
            appearance_seed: None,
            gender: None,
            model,
            wearing: Wearing::default(),
            attire: Default::default(),
            id: ActorTarget::from_digest([id; 32]),
            name: format!("actor-{id}"),
            description: String::new(),
            position: pos,
            hostile: !is_self,
            injury: None,
            is_self,
        }
    }

    fn cell(key: &str, x: i32) -> CellView {
        CellView {
            key: key.into(),
            position: Position { x, y: 0, z: 0 },
            wall: false,
            lit: true,
            door: None,
            trap: None,
            stairs_up: false,
            stairs_down: false,
            material: String::new(),
            asset: None,
            object_presentation: None,
            place_hint: false,
            style: None,
            visible_faces: 0,
            face_overrides: Vec::new(),
        }
    }

    fn test_world() -> World {
        let mut world = World::new();
        let mut materials = Assets::<StandardMaterial>::default();
        let meshes = Assets::<Mesh>::default();
        world.insert_resource(PropLibrary::new(crate::props::PropMaterials::new(
            &mut materials,
        )));
        world.insert_resource(Palette {
            ring: default(),
            cave_mat: default(),
            surface_mats: default(),
            mixed_mats: default(),
            crystal_mat: default(),
            hostile_ring: default(),
            atlas: None,
        });
        world.insert_resource(materials);
        world.insert_resource(meshes);
        world.init_resource::<Game>();
        world.init_resource::<creatures::loading::GenericStandIns>();
        world
    }

    fn apply_view(world: &mut World, view: &View) {
        let mut state = SystemState::<(
            Commands,
            ResMut<Game>,
            Res<Palette>,
            ResMut<PropLibrary>,
            ResMut<Assets<Mesh>>,
            ResMut<creatures::loading::GenericStandIns>,
            Query<&mut ActorBody>,
            Query<
                (
                    &mut Transform,
                    &mut Anim,
                    &mut creatures::Rig,
                    Has<creatures::loading::PendingModel>,
                ),
                With<ActorBody>,
            >,
        )>::new(world);
        let (
            mut commands,
            mut game,
            palette,
            mut library,
            mut meshes,
            mut generics,
            mut bodies,
            mut actor_states,
        ) = state.get_mut(world).unwrap();
        align(&mut commands, &mut game, view);
        generics.set_palette(&view.palette_creatures);
        build_actors(
            &mut commands,
            &mut game,
            &palette,
            &mut library,
            &mut meshes,
            Some(&mut generics),
            view,
            &mut bodies,
            &mut actor_states,
        );
        game.view = Some(view.clone());
        game.view_serial += 1;
        state.apply(world);
    }

    #[test]
    fn death_outcome_before_a_new_picture_reuses_the_departing_actor_rig() {
        let mut world = test_world();
        let mob_id = ActorTarget::from_digest([2; 32]);
        let unknown = ActorTarget::from_digest([3; 32]);
        let mut picture = crate::test_support::view(1);
        picture.visible = vec![cell("mat-0", 0)];
        picture.actors = vec![
            actor(1, CreatureModel::Human, Position { x: 0, y: 0, z: 0 }, true),
            actor(2, CreatureModel::Orc, Position { x: 2, y: 0, z: 0 }, false),
        ];
        apply_view(&mut world, &picture);
        let original = world.resource::<Game>().actors[&mob_id];
        world
            .entity_mut(original)
            .remove::<creatures::loading::PendingModel>();

        // A semantic outcome discloses death while retaining the old picture.
        picture.events = vec![Happening::Died(mob_id), Happening::Died(unknown)];
        apply_view(&mut world, &picture);
        assert_eq!(world.resource::<Game>().actors[&mob_id], original);
        assert_eq!(
            world.resource::<Game>().revealed_deaths,
            HashSet::from([mob_id])
        );

        // The later picture removes the actor, but does not repeat the cue.
        picture.events.clear();
        picture.activity.generation += 1;
        picture.actors.retain(|actor| actor.id != mob_id);
        apply_view(&mut world, &picture);
        let game = world.resource::<Game>();
        assert!(!game.actors.contains_key(&mob_id));
        assert!(!game.dormant_actors.contains_key(&mob_id));
        assert!(game.revealed_deaths.is_empty());
        assert_eq!(game.dying.len(), 1);
        assert_eq!(game.dying[0].id, mob_id);
        assert_eq!(game.dying[0].entity, original);
    }

    #[test]
    fn discontinuous_plane_jump_preserves_co_present_actors_and_parks_departed_ones() {
        let mut world = test_world();
        let player_id = ActorTarget::from_digest([1; 32]);
        let mob_id = ActorTarget::from_digest([2; 32]);

        // Initial view on Material plane: player + mob both visible.
        let mut material = crate::test_support::view(1);
        material.visible = vec![cell("mat-0", 0)];
        material.actors = vec![
            actor(1, CreatureModel::Human, Position { x: 0, y: 0, z: 0 }, true),
            actor(2, CreatureModel::Orc, Position { x: 2, y: 0, z: 0 }, false),
        ];
        apply_view(&mut world, &material);
        let player_entity = world.resource::<Game>().actors[&player_id];
        let mob_entity = world.resource::<Game>().actors[&mob_id];

        // Simulate that the mob's model finished loading before departing.
        world
            .entity_mut(mob_entity)
            .remove::<creatures::loading::PendingModel>();

        // A pending cue from the old presentation must not turn a
        // disappearance in the other plane into a death there.
        world.resource_mut::<Game>().revealed_deaths.insert(mob_id);

        // Plane shift to Ethereal (discontinuous cell keys, same session/branch):
        // player is present on Ethereal; Orc stays on Material.
        let mut ethereal = crate::test_support::view(2);
        ethereal.visible = vec![cell("eth-0", 0)];
        ethereal.actors = vec![actor(
            1,
            CreatureModel::Human,
            Position { x: 0, y: 0, z: 0 },
            true,
        )];
        apply_view(&mut world, &ethereal);

        let game = world.resource::<Game>();
        assert!(game.revealed_deaths.is_empty());
        assert_eq!(
            game.actors.get(&player_id).copied(),
            Some(player_entity),
            "player entity must stay resident across plane shifts without reloading"
        );
        assert!(
            !game.actors.contains_key(&mob_id),
            "departed mob must leave active game.actors"
        );
        assert_eq!(
            game.dormant_actors.get(&mob_id).map(|d| d.entity),
            Some(mob_entity),
            "departed mob must park in dormant_actors"
        );
        assert_eq!(
            world.get::<Visibility>(mob_entity),
            Some(&Visibility::Hidden),
            "dormant mob must be hidden"
        );
        assert!(
            world.get::<crate::picking::Pick>(mob_entity).is_none(),
            "dormant mob must not remain pickable"
        );
        assert!(world.get::<creatures::Parked>(mob_entity).is_some());
        assert!(world.get::<creatures::Parked>(player_entity).is_none());

        // Return to Material plane: both player and Orc reuse their exact entities!
        let mut back = crate::test_support::view(3);
        back.visible = vec![cell("mat-0", 0)];
        back.actors = material.actors.clone();
        apply_view(&mut world, &back);

        let game = world.resource::<Game>();
        assert_eq!(game.actors.get(&player_id).copied(), Some(player_entity));
        assert_eq!(
            game.actors.get(&mob_id).copied(),
            Some(mob_entity),
            "returning mob must reactivate its parked entity in O(1)"
        );
        assert!(game.dormant_actors.is_empty());
        assert!(world.get::<creatures::Parked>(mob_entity).is_none());
        assert_eq!(
            world.get::<Visibility>(mob_entity),
            Some(&Visibility::Inherited)
        );
        assert!(world.get::<crate::picking::Pick>(mob_entity).is_some());
    }

    #[test]
    fn amortized_dormant_eviction_caps_per_frame_and_prefers_off_palette() {
        let mut world = test_world();
        world
            .resource_mut::<creatures::loading::GenericStandIns>()
            .set_palette(&[CreatureModel::Orc]);

        // Park 3 off-palette Trolls and 1 on-palette Orc past the TTL.
        for i in 1_u8..=4 {
            let model = if i == 4 {
                CreatureModel::Orc
            } else {
                CreatureModel::Troll
            };
            let label = world.spawn_empty().id();
            let ring = world.spawn_empty().id();
            let entity = world
                .spawn(ActorBody {
                    appearance: crate::creatures::BodyAppearance::new(model, None, None),
                    appearance_key: String::new(),
                    wearing: Wearing::default(),
                    hostile: true,
                    goal: Vec3::ZERO,
                    walk: Default::default(),
                    own: false,
                    label,
                    ring,
                    name: String::new(),
                    height: 1.0,
                })
                .id();
            let mut game = world.resource_mut::<Game>();
            game.labels.insert(label);
            game.dormant_actors.insert(
                ActorTarget::from_digest([i; 32]),
                crate::DormantActor {
                    entity,
                    model,
                    grips: None,
                    last_seen: u64::from(i),
                },
            );
        }
        world.resource_mut::<Game>().view_serial = DORMANT_OFF_PALETTE_TTL + 10;

        let mut schedule = Schedule::default();
        schedule.add_systems(evict_dormant);

        // First frame evicts at most DORMANT_EVICT_PER_FRAME (2) oldest off-palette Trolls.
        schedule.run(&mut world);
        let remaining = &world.resource::<Game>().dormant_actors;
        assert_eq!(remaining.len(), 2);
        assert!(remaining.contains_key(&ActorTarget::from_digest([3; 32])));
        assert!(remaining.contains_key(&ActorTarget::from_digest([4; 32])));

        // Second frame evicts the 3rd off-palette Troll and keeps on-palette Orc.
        schedule.run(&mut world);
        let remaining = &world.resource::<Game>().dormant_actors;
        assert_eq!(remaining.len(), 1);
        assert!(remaining.contains_key(&ActorTarget::from_digest([4; 32])));
    }

    #[test]
    fn stair_orientation_faces_open_approach_and_backs_against_walls() {
        let solid = || Solid {
            seen: true,
            lit: true,
            key: 1,
        };
        let center = IVec3::ZERO;
        let empty_blocked = HashSet::new();
        // Open room: prefers +Z (0.0 rad, facing the 3/4 camera).
        let open = HashMap::new();
        assert!((stair_orientation(center, &open, &empty_blocked) - 0.0).abs() < 1e-5);

        // Solid wall to the west (-X): backs against -X, faces east (+X = +PI/2).
        let mut west_wall = HashMap::new();
        west_wall.insert(IVec3::NEG_X, solid());
        assert!(
            (stair_orientation(center, &west_wall, &empty_blocked) - std::f32::consts::FRAC_PI_2)
                .abs()
                < 1e-5
        );

        // Solid wall to the south (+Z): backs against +Z, faces north (-Z = PI).
        let mut south_wall = HashMap::new();
        south_wall.insert(IVec3::Z, solid());
        assert!(
            (stair_orientation(center, &south_wall, &empty_blocked) - std::f32::consts::PI).abs()
                < 1e-5
        );

        // Blocked cell (door/trap/item) to the south (+Z): avoids spilling onto
        // or flanking the blocked cell, facing north (-Z = PI) with clear sides.
        let mut blocked_south = HashSet::new();
        blocked_south.insert(IVec3::Z);
        assert!(
            (stair_orientation(center, &open, &blocked_south) - std::f32::consts::PI).abs() < 1e-5
        );
    }
}
