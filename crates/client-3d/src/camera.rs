//! Camera-relative controls and frame interpolation.
use super::*;

mod cutaway;

use bevy::core_pipeline::Skybox;

fn suspended_mist(atmosphere: Option<&tor_protocol::AtmosphereView>) -> bool {
    atmosphere
        .is_some_and(|a| a.gravity == Some([0; 3]) && a.effect.as_deref() == Some("effect.haze"))
}

pub(super) fn update_mist_sky(
    mut commands: Commands,
    game: Res<Game>,
    camera: Query<(Entity, Option<&Skybox>), crate::portrait::ExplorationCamera>,
    mut images: ResMut<Assets<Image>>,
    mut texture: Local<Option<Handle<Image>>>,
) {
    let Ok((entity, sky)) = camera.single() else {
        return;
    };
    let atmosphere = game.view.as_ref().and_then(|view| view.atmosphere.as_ref());
    if suspended_mist(atmosphere) {
        if sky.is_none() {
            let image = texture.get_or_insert_with(|| images.add(crate::surface::grey_mist_sky()));
            commands.entity(entity).insert(Skybox {
                image: image.clone(),
                // Cubemap texels encode the intended mist at the reference
                // camera exposure. Skybox brightness is measured in cd/m².
                brightness: bevy::render::camera::Exposure::default().exposure().recip(),
                rotation: Quat::IDENTITY,
            });
        }
    } else if sky.is_some_and(|sky| Some(&sky.image) == texture.as_ref()) {
        commands.entity(entity).remove::<Skybox>();
    }
}

type ActorLabelFilter = (With<Label>, Without<ActorBody>);

#[cfg(test)]
mod tests;

#[allow(clippy::too_many_arguments)]
pub(super) fn input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    motion_events: Option<Res<Events<MouseMotion>>>,
    mut motion_cursor: Local<bevy::ecs::event::EventCursor<MouseMotion>>,
    mut wheel: EventReader<MouseWheel>,
    time: Res<Time>,
    net: Res<Net>,
    mut game: ResMut<Game>,
    mut rig: ResMut<CameraRig>,
    ui: crate::inventory::InputCapture,
) {
    // Typed advancement commands neither turn the camera nor move.
    if game.screen.is_some() || ui.keyboard(&game, &keys) {
        wheel.clear();
        if let Some(events) = motion_events.as_deref() {
            let _ = motion_cursor.read(events).count();
        }
        return;
    }
    // 3D-specific camera rotation on F2/F3 (freeing Q/E for ASCII drink/eat)
    // plus middle-mouse horizontal drag for smooth orbit.
    if keys.just_pressed(KeyCode::F2) {
        rig.facing -= 1;
    }
    if keys.just_pressed(KeyCode::F3) {
        rig.facing += 1;
    }
    if let Some(events) = motion_events.as_deref() {
        if mouse
            .as_deref()
            .is_some_and(|m| m.pressed(MouseButton::Middle))
            && !ui.pointer()
        {
            let dx: f32 = motion_cursor.read(events).map(|e| e.delta.x).sum();
            if dx.abs() > 14.0 {
                rig.facing += if dx > 0.0 { 1 } else { -1 };
            }
        } else {
            let _ = motion_cursor.read(events).count();
        }
    }
    if ui.pointer() {
        wheel.clear();
    } else {
        for event in wheel.read() {
            rig.distance = (rig.distance - event.y * 0.8).clamp(4.0, 32.0);
        }
    }
    game.since_send += time.delta_secs();
    if game.busy || game.fatal {
        return;
    }
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    // A key pressed and released within one slow frame is only just pressed,
    // yet it is still the player's tap.
    let down = |code: KeyCode| keys.pressed(code) || keys.just_pressed(code);
    let pressed = |codes: &[KeyCode]| codes.iter().any(|&code| down(code));
    let fresh = |codes: &[KeyCode]| keys.any_just_pressed(codes.iter().copied());

    let (command, tapped_move) = if fresh(&[KeyCode::F6]) || (ctrl && fresh(&[KeyCode::Tab])) {
        (Some(Cmd::Control), false)
    } else if !shift && fresh(&[KeyCode::F7]) {
        (Some(Cmd::ReturnPlane), false)
    } else if fresh(&[KeyCode::PageUp]) || (shift && fresh(&[KeyCode::Comma])) {
        (Some(Cmd::Move(Direction::Up)), true)
    } else if fresh(&[KeyCode::PageDown]) || (shift && fresh(&[KeyCode::Period])) {
        (Some(Cmd::Move(Direction::Down)), true)
    } else if !ctrl && !shift {
        // Screen-relative heading from Arrows, Numpad, or ASCII vi-keys (hjklyubn).
        let direct = [
            (KeyCode::Numpad8, (0, 1)),
            (KeyCode::Numpad9, (1, 1)),
            (KeyCode::Numpad6, (1, 0)),
            (KeyCode::Numpad3, (1, -1)),
            (KeyCode::Numpad2, (0, -1)),
            (KeyCode::Numpad1, (-1, -1)),
            (KeyCode::Numpad4, (-1, 0)),
            (KeyCode::Numpad7, (-1, 1)),
            (KeyCode::KeyK, (0, 1)),
            (KeyCode::KeyU, (1, 1)),
            (KeyCode::KeyL, (1, 0)),
            (KeyCode::KeyN, (1, -1)),
            (KeyCode::KeyJ, (0, -1)),
            (KeyCode::KeyB, (-1, -1)),
            (KeyCode::KeyH, (-1, 0)),
            (KeyCode::KeyY, (-1, 1)),
        ];
        let mut heading = direct.iter().find(|(k, _)| down(*k)).map(|(_, d)| *d);
        if heading.is_none() {
            let x = i32::from(pressed(&[KeyCode::ArrowRight]))
                - i32::from(pressed(&[KeyCode::ArrowLeft]));
            let y =
                i32::from(pressed(&[KeyCode::ArrowUp])) - i32::from(pressed(&[KeyCode::ArrowDown]));
            heading = (x, y).ne(&(0, 0)).then_some((x, y));
        }
        let movement_keys = [
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
            KeyCode::Numpad1,
            KeyCode::Numpad2,
            KeyCode::Numpad3,
            KeyCode::Numpad4,
            KeyCode::Numpad6,
            KeyCode::Numpad7,
            KeyCode::Numpad8,
            KeyCode::Numpad9,
            KeyCode::KeyH,
            KeyCode::KeyJ,
            KeyCode::KeyK,
            KeyCode::KeyL,
            KeyCode::KeyY,
            KeyCode::KeyU,
            KeyCode::KeyB,
            KeyCode::KeyN,
        ];
        let tapped = fresh(&movement_keys);
        let repeat = game.since_send > 0.16;
        match heading {
            Some((x, y)) if tapped || repeat => {
                let local = [
                    (0, 1),
                    (1, 1),
                    (1, 0),
                    (1, -1),
                    (0, -1),
                    (-1, -1),
                    (-1, 0),
                    (-1, 1),
                ]
                .iter()
                .position(|d| *d == (x, y))
                .unwrap_or(0) as i32;
                (
                    Some(Cmd::Move(
                        COMPASS[(local + rig.facing).rem_euclid(8) as usize],
                    )),
                    tapped,
                )
            }
            _ if fresh(&[KeyCode::Space, KeyCode::Numpad5, KeyCode::Period]) => {
                (Some(Cmd::Wait), false)
            }
            _ => (None, false),
        }
    } else {
        (None, false)
    };
    let aimed = match (&command, &game.aiming) {
        (Some(Cmd::Move(direction)), Some(aim)) => aim.along(*direction),
        _ => None,
    };
    let command = match aimed {
        Some(aimed) => {
            game.aiming = None;
            Some(aimed)
        }
        None => command,
    };
    if let Some(command) = command {
        if matches!(command, Cmd::Move(_)) {
            game.send_move(&net, command, tapped_move);
        } else {
            game.send(&net, command);
        }
    }
}

pub(super) fn rig_camera(
    time: Res<Time>,
    mut game: ResMut<Game>,
    mut rig: ResMut<CameraRig>,
    mut camera: Query<(&mut Transform, &Projection), WorldCameraFilter>,
    mut torch: Query<&mut Transform, (With<Torch>, Without<Camera3d>)>,
    bodies: Query<(&ActorBody, &Transform), BodyFilter>,
    framing: crate::inventory::Framing,
) {
    let dt = time.delta_secs();
    // Follow timed movement, including its endpoint if the picture is late.
    let presented = bodies
        .iter()
        .filter(|(body, _)| body.own)
        .find_map(|(body, transform)| {
            if body.walk.walking() {
                Some(transform.translation)
            } else {
                body.walk
                    .awaiting_picture(game.view.as_ref()?.picture_sequence)
            }
        });
    let player = presented.unwrap_or_else(|| stand(game.feet_world)) + Vec3::Y * 0.65;
    let smooth = 1.0 - (-dt * 7.0).exp();
    if game.snap_camera {
        rig.focus = player;
        game.snap_camera = false;
    } else {
        rig.focus = rig.focus.lerp(player, smooth);
    }
    let goal_yaw = rig.facing as f32 * std::f32::consts::FRAC_PI_4;
    rig.yaw += (goal_yaw - rig.yaw) * (1.0 - (-dt * 9.0).exp());
    // Facing north at yaw 0: the camera sits south of the player (+z).
    let forward = Vec3::new(rig.yaw.sin(), 0.0, -rig.yaw.cos());
    let coverage = framing.coverage(&game);
    rig.panel_coverage += (coverage - rig.panel_coverage) * (1.0 - (-dt * 10.0).exp());
    if let Ok((mut transform, projection)) = camera.single_mut() {
        *transform = framed_camera(
            rig.focus,
            forward,
            rig.distance,
            projection,
            rig.panel_coverage,
        );
    }
    if let Ok(mut transform) = torch.single_mut() {
        transform.translation = rig.focus + Vec3::Y * 1.4;
    }
}

type BodyFilter = (Without<Camera3d>, Without<Torch>);

type WorldCameraFilter = (
    With<Camera3d>,
    Without<Torch>,
    Without<crate::portrait::PortraitCamera>,
);

/// Shift the view, keeping actor positions, heading, focus and torch authoritative.
fn framed_camera(
    focus: Vec3,
    forward: Vec3,
    distance: f32,
    projection: &Projection,
    coverage: f32,
) -> Transform {
    let pitch = 0.95f32;
    let eye = focus - forward * distance * pitch.cos() + Vec3::Y * distance * pitch.sin();
    let half_width = match projection {
        Projection::Perspective(p) => distance * (p.fov * 0.5).tan() * p.aspect_ratio,
        Projection::Orthographic(p) => p.area.width() * 0.5,
        _ => 0.0,
    };
    let shift = forward.cross(Vec3::Y) * half_width * coverage;
    Transform::from_translation(eye + shift).looking_at(focus + shift, Vec3::Y)
}

/// Tell every surface material where the player and camera are, for the cutaway,
/// and harmonize biome-level orthogonal haze, finish roughness, and distance fog.
#[allow(clippy::too_many_arguments)]
pub(super) fn update_cave_params(
    rig: Res<CameraRig>,
    palette: Res<Palette>,
    mut materials: ResMut<Assets<CaveMaterial>>,
    mut camera: Query<
        (&Transform, Option<&Projection>, Option<&mut DistanceFog>),
        crate::portrait::ExplorationCamera,
    >,
    game: Option<Res<Game>>,
    bodies: Query<(&ActorBody, &Transform)>,
    mut cutaway: Local<cutaway::Cutaway>,
) {
    let Ok((eye, projection, fog)) = camera.single_mut() else {
        return;
    };
    let cut = game
        .as_deref()
        .map(|game| cutaway.update(game, eye, projection, &bodies));
    let obs_style = game
        .as_deref()
        .and_then(|g| g.view.as_ref())
        .and_then(|v| v.atmosphere.as_ref())
        .map(|a| crate::cave::CaveStyle::from_atmosphere(Some(a)));
    if let (Some(mut fog), Some(style)) = (fog, obs_style) {
        let tint = style.blended_fog_tint();
        let haze = style.effect.haze_strength();
        let target_color = Color::srgb(
            tint[0] + haze * 0.08,
            tint[1] + haze * 0.09,
            tint[2] + haze * 0.11,
        );
        fog.color = target_color;
    }
    let obs_haze = obs_style.map_or(0.0, |s| s.effect.haze_strength());
    let obs_rough_delta = obs_style.map_or(0.0, |s| s.finish.roughness_delta());
    let floor = rig.focus.y - 0.65;
    let player = (rig.focus + Vec3::Y * 0.1).extend(floor);
    let camera = eye.translation.extend(1.55);
    for (idx, handle) in palette.surface_mats.iter().enumerate() {
        let Some(material) = materials.get(handle) else {
            continue;
        };
        let surface_haze = crate::cave::CaveSurface::ALL[idx]
            .visual_def()
            .wall_a
            .w
            .max(obs_haze);
        // In Bevy 0.16, even an unchanged get_mut emits AssetEvent::Modified,
        // causing the renderer to recreate this material's GPU bind group.
        let params = &material.extension.params;
        if params.player == player
            && params.camera == camera
            && (params.wall_a.w - surface_haze).abs() < 1e-4
            && (params.floor_a.w - obs_rough_delta).abs() < 1e-4
            && cut.is_none_or(|(origin, words)| {
                params.cut_origin == origin && &params.cut_columns == words
            })
        {
            continue;
        }
        if let Some(material) = materials.get_mut(handle) {
            material.extension.params.player = player;
            material.extension.params.camera = camera;
            material.extension.params.wall_a.w = surface_haze;
            material.extension.params.floor_a.w = obs_rough_delta;
            if let Some((origin, words)) = cut {
                material.extension.params.cut_origin = origin;
                material.extension.params.cut_columns = *words;
            }
        }
    }
    for (key, handle) in &palette.mixed_mats {
        let Some(material) = materials.get(handle) else {
            continue;
        };
        let surface_haze = key
            .primary
            .visual_def()
            .wall_a
            .w
            .max(key.secondary.visual_def().wall_a.w)
            .max(obs_haze);
        let params = &material.extension.params;
        if params.player == player
            && params.camera == camera
            && (params.wall_a.w - surface_haze).abs() < 1e-4
            && (params.floor_a.w - obs_rough_delta).abs() < 1e-4
            && cut.is_none_or(|(origin, words)| {
                params.cut_origin == origin && &params.cut_columns == words
            })
        {
            continue;
        }
        if let Some(material) = materials.get_mut(handle) {
            material.extension.params.player = player;
            material.extension.params.camera = camera;
            material.extension.params.wall_a.w = surface_haze;
            material.extension.params.floor_a.w = obs_rough_delta;
            if let Some((origin, words)) = cut {
                material.extension.params.cut_origin = origin;
                material.extension.params.cut_columns = *words;
            }
        }
    }
}

/// Interpolate one disclosed step. A coalesced move or a floor change supplies
/// only its destination. Completing short steps exactly keeps the next step adjacent.
fn observed_position(at: Vec3, goal: Vec3, dt: f32) -> Vec3 {
    if (goal - at).abs().max_element() > 1.0 {
        goal
    } else {
        at.move_towards(goal, 8.0 * dt)
    }
}

struct Nameplate {
    label: Entity,
    top_left: Vec2,
    reserved: Rect,
    hovered: bool,
    hostile: bool,
    distance: f32,
}

#[derive(Default)]
pub(super) struct Nameplates {
    candidates: Vec<Nameplate>,
    occupied: Vec<Rect>,
}

impl Nameplates {
    fn place(
        &mut self,
        obstacles: impl IntoIterator<Item = Rect>,
        mut update: impl FnMut(Entity, Option<Vec2>),
    ) {
        // Prefer the requested name, then danger, then nearby actors. Stable
        // ties keep ECS iteration order from changing which names are shown.
        self.candidates
            .sort_unstable_by_key(|p| (!p.hovered, !p.hostile, p.distance.floor() as u32, p.label));
        self.occupied.clear();
        self.occupied.extend(obstacles);
        for p in self.candidates.drain(..) {
            let free = self
                .occupied
                .iter()
                .all(|r| r.intersect(p.reserved).is_empty());
            if free {
                self.occupied.push(p.reserved);
            }
            update(p.label, free.then_some(p.top_left));
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct NameplateUi<'w, 's> {
    hover: Option<Res<'w, interact::Hover>>,
    dock: Query<
        'w,
        's,
        (
            &'static ComputedNode,
            &'static GlobalTransform,
            &'static InheritedVisibility,
        ),
        With<crate::hud::DockFootprint>,
    >,
}

pub(super) fn follow_actors(
    time: Res<Time>,
    game: Option<Res<crate::Game>>,
    ui: NameplateUi,
    mut layout: Local<Nameplates>,
    mut bodies: Query<(&mut ActorBody, &mut Transform, Option<&Visibility>)>,
    mut labels: Query<(&mut Node, &mut Visibility, &ComputedNode), ActorLabelFilter>,
    camera: Query<(&Camera, &GlobalTransform), crate::portrait::ExplorationCamera>,
) {
    let smooth = 1.0 - (-time.delta_secs() * 12.0).exp();
    let Ok((camera, eye)) = camera.single() else {
        return;
    };
    // Offline reviews and tests run without a game: nothing walks a path there.
    let (now, skips) = game
        .as_ref()
        .map_or((0.0, 0), |game| (game.playback.now, game.playback.skips));
    let observing = game
        .as_ref()
        .and_then(|game| game.view.as_ref())
        .is_some_and(|view| !view.has_control);
    let picture = game
        .as_ref()
        .and_then(|game| game.view.as_ref())
        .map(|view| view.picture_sequence);
    let hovered = ui.hover.and_then(|h| h.cell);
    let viewport = camera.logical_viewport_size().unwrap_or_default();
    for (mut body, mut transform, body_visibility) in &mut bodies {
        // Parked dormant actors stay hidden; never project or unhide their labels.
        if matches!(body_visibility, Some(Visibility::Hidden)) {
            if let Ok((_, mut visibility, _)) = labels.get_mut(body.label) {
                visibility.set_if_neq(Visibility::Hidden);
            }
            continue;
        }
        // Disclosed steps walk their timed legs back to back at a steady pace;
        // anything else (a snap, a teleport, a finished walk) eases to the goal.
        let pose = body.walk.at(now, skips);
        match pose {
            crate::playback::Pose::At(at) => transform.translation = at,
            crate::playback::Pose::Hold => {}
            crate::playback::Pose::Free => {
                if let Some(endpoint) =
                    picture.and_then(|sequence| body.walk.awaiting_picture(sequence))
                {
                    transform.translation = endpoint;
                } else {
                    transform.translation = if observing {
                        observed_position(transform.translation, body.goal, time.delta_secs())
                    } else {
                        transform.translation.lerp(body.goal, smooth)
                    };
                }
            }
        }
        if let Ok((_, mut visibility, measured)) = labels.get_mut(body.label) {
            let head = transform.translation + Vec3::Y * (body.height + 0.15);
            // Layout sizes are physical pixels, projections are logical.
            // Wait for first layout rather than guessing from UTF-8 length.
            let size = measured.size() * measured.inverse_scale_factor();
            let at = camera.world_to_viewport(eye, head).ok().filter(|at| {
                !body.own
                    && !body.name.is_empty()
                    && size.min_element() > 0.0
                    && at.cmpge(Vec2::ZERO).all()
                    && at.cmple(viewport).all()
            });
            let Some(at) = at else {
                visibility.set_if_neq(Visibility::Hidden);
                continue;
            };
            let distance = eye.translation().distance(head);
            let top_left = (at - Vec2::new(size.x * 0.5, size.y))
                .round()
                .clamp(Vec2::ZERO, (viewport - size).max(Vec2::ZERO));
            let gap = if distance > 10.0 * body.height.max(1.0) {
                Vec2::new(32.0, 20.0)
            } else {
                Vec2::new(4.0, 2.0)
            };
            let cell = (body.goal.xzy() + Vec3::Z * 0.5).round().as_ivec3();
            layout.candidates.push(Nameplate {
                label: body.label,
                top_left,
                reserved: Rect::from_corners(top_left - gap, top_left + size + gap),
                hovered: hovered == Some(cell),
                hostile: body.hostile,
                distance,
            });
        }
    }
    let obstacles = ui.dock.iter().filter_map(|(node, frame, visible)| {
        let scale = node.inverse_scale_factor();
        (visible.get() && node.size().min_element() > 0.0).then(|| {
            Rect::from_center_size(frame.translation().truncate() * scale, node.size() * scale)
        })
    });
    layout.place(obstacles, |label, position| {
        if let Ok((mut node, mut visibility, _)) = labels.get_mut(label) {
            if let Some(at) = position {
                if node.left != Val::Px(at.x) || node.top != Val::Px(at.y) {
                    node.left = Val::Px(at.x);
                    node.top = Val::Px(at.y);
                }
                visibility.set_if_neq(Visibility::Visible);
            } else {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    });
}

pub(super) fn torch_flicker(
    time: Res<Time>,
    mut game: ResMut<Game>,
    mut torch: Query<(&mut PointLight, &mut Visibility), With<Torch>>,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let mut trigger_hurt = false;
    game.pending_hurts.retain_mut(|remaining| {
        *remaining -= dt;
        if *remaining <= 0.0 {
            trigger_hurt = true;
            false
        } else {
            true
        }
    });
    if trigger_hurt {
        game.hurt = 0.35;
    } else if game.hurt > 0.0 {
        game.hurt = (game.hurt - dt).max(0.0);
    }
    let red = game.hurt / 0.35;
    let flicker = 1.0 + 0.06 * (t * 11.0).sin() + 0.04 * (t * 23.7).sin() + 0.03 * (t * 5.3).cos();
    if let Ok((mut light, mut visibility)) = torch.single_mut() {
        let lit = game
            .view
            .as_ref()
            .is_some_and(|view| lighting::is_lit(view, view.feet));
        // A visible point light can still enter clustering and shadow passes
        // at zero intensity. Keep the profile's shadow policy across relighting.
        visibility.set_if_neq(if lit {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        light.intensity = if lit {
            260_000.0 * flicker * (1.0 + red)
        } else {
            0.0
        };
        light.color = Color::srgb(1.0, 0.72 * (1.0 - red * 0.8), 0.42 * (1.0 - red * 0.8));
    }
}
