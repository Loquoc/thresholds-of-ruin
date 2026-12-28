//! Fewer, fuller passes for tile-based graphics chips. Such a chip draws in
//! memory of its own and moves the whole picture out and back for every pass.
//! The engine takes one for solid things, one for clear things, one to finish
//! the picture, one for the interface and one to copy it to the screen. Here
//! the scene takes one pass, and the rest another that draws on the screen.
use super::post::{Quick, QuickFinish};
use bevy::{
    camera::CameraOutputMode,
    core_pipeline::{
        core_3d::{
            main_opaque_pass_3d, main_transparent_pass_3d, AlphaMask3d, Opaque3d, Transparent3d,
        },
        skybox::SkyboxPipelineId,
        tonemapping::tonemapping,
        upscaling::upscaling,
        Core3d, Core3dSystems,
    },
    prelude::*,
    render::{
        camera::ExtractedCamera,
        render_phase::{
            BinnedRenderPhase, SortedRenderPhase, ViewBinnedRenderPhases, ViewSortedRenderPhases,
        },
        render_resource::{RenderPassDescriptor, StoreOp},
        renderer::{RenderContext, ViewQuery},
        view::{prepare_view_targets, ExtractedView, ViewDepthStencilTexture, ViewTarget},
        Render, RenderApp, RenderSystems,
    },
    ui_render::{ui_pass, TransparentUi, UiCameraView},
};

/// This frame the view's last pass draws straight on the screen's picture.
#[derive(Component)]
pub(super) struct Straight;

pub(super) fn build(app: &mut App) {
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render
        .init_resource::<Aside>()
        .add_systems(
            Render,
            choose
                .after(prepare_view_targets)
                .in_set(RenderSystems::PrepareViews)
                .before(RenderSystems::Queue),
        )
        .add_systems(
            Core3d,
            (
                (scene, set_scene_aside).chain().before(main_opaque_pass_3d),
                return_scene.after(main_transparent_pass_3d),
            )
                .in_set(Core3dSystems::MainPass),
        )
        .add_systems(
            Core3d,
            (
                finish
                    .after(tonemapping)
                    .after(super::post::finish)
                    .in_set(Core3dSystems::PostProcess),
                set_interface_aside
                    .after(Core3dSystems::PostProcess)
                    .before(ui_pass),
                return_interface.after(ui_pass).before(upscaling),
            )
                .chain(),
        );
}

/// Phases the engine must not draw again. It passes over a view without one.
#[derive(Resource, Default)]
struct Aside {
    solid: Option<BinnedRenderPhase<Opaque3d>>,
    masked: Option<BinnedRenderPhase<AlphaMask3d>>,
    clear: Option<SortedRenderPhase<Transparent3d>>,
    interface: Option<SortedRenderPhase<TransparentUi>>,
}

/// The interface's shaders are made for the picture they draw on, so this is
/// settled before anything queues them.
fn choose(
    mut commands: Commands,
    mut views: Query<
        (
            Entity,
            &mut ExtractedCamera,
            &ViewTarget,
            Option<&UiCameraView>,
        ),
        With<QuickFinish>,
    >,
    mut interfaces: Query<&mut ExtractedView>,
    quick: Quick,
) {
    for (entity, mut camera, target, interface) in &mut views {
        let format = target
            .out_texture_view_format()
            // Another camera's picture may be under this one, or beside it.
            .filter(|_| alone(&camera))
            .filter(|&format| quick.ready(format));
        let Some(format) = format else {
            commands.entity(entity).remove::<Straight>();
            continue;
        };
        commands.entity(entity).insert(Straight);
        // Nothing is left to copy.
        camera.output_mode = CameraOutputMode::Skip;
        if let Some(mut view) = interface.and_then(|view| interfaces.get_mut(view.0).ok()) {
            view.target_format = format;
        }
    }
}

fn alone(camera: &ExtractedCamera) -> bool {
    camera.viewport.is_none()
        && camera.sorted_camera_index_for_target == 0
        && matches!(
            camera.output_mode,
            CameraOutputMode::Write {
                blend_state: None,
                ..
            }
        )
}

fn scene(
    world: &World,
    view: ViewQuery<
        (&ExtractedView, &ViewTarget, &ViewDepthStencilTexture),
        (With<Straight>, Without<SkyboxPipelineId>),
    >,
    solid: Res<ViewBinnedRenderPhases<Opaque3d>>,
    masked: Res<ViewBinnedRenderPhases<AlphaMask3d>>,
    clear: Res<ViewSortedRenderPhases<Transparent3d>>,
    mut ctx: RenderContext,
) {
    let entity = view.entity();
    let (extracted, target, depth) = view.into_inner();
    let id = &extracted.retained_view_entity;
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("scene"),
        color_attachments: &[Some(target.get_color_attachment())],
        // Nothing looks at depth once the scene is drawn.
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Discard)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let drawn = [
        solid.get(id).map(|p| p.render(&mut pass, world, entity)),
        masked.get(id).map(|p| p.render(&mut pass, world, entity)),
        clear.get(id).map(|p| p.render(&mut pass, world, entity)),
    ];
    for error in drawn.into_iter().flatten().filter_map(Result::err) {
        error!("Could not draw part of the scene: {error:?}");
    }
}

fn set_scene_aside(
    view: ViewQuery<&ExtractedView, (With<Straight>, Without<SkyboxPipelineId>)>,
    mut solid: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    mut masked: ResMut<ViewBinnedRenderPhases<AlphaMask3d>>,
    mut clear: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    mut aside: ResMut<Aside>,
) {
    let id = view.into_inner().retained_view_entity;
    aside.solid = solid.remove(&id);
    aside.masked = masked.remove(&id);
    aside.clear = clear.remove(&id);
}

fn return_scene(
    view: ViewQuery<&ExtractedView>,
    mut solid: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    mut masked: ResMut<ViewBinnedRenderPhases<AlphaMask3d>>,
    mut clear: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    mut aside: ResMut<Aside>,
) {
    let id = view.into_inner().retained_view_entity;
    solid.extend(aside.solid.take().map(|phase| (id, phase)));
    masked.extend(aside.masked.take().map(|phase| (id, phase)));
    clear.extend(aside.clear.take().map(|phase| (id, phase)));
}

/// Finishes the picture on the screen's own and draws the interface over it.
fn finish(
    world: &World,
    view: ViewQuery<(&ViewTarget, Option<&UiCameraView>), With<Straight>>,
    interfaces: Query<&ExtractedView>,
    phases: Res<ViewSortedRenderPhases<TransparentUi>>,
    quick: Quick,
    mut ctx: RenderContext,
) {
    let (target, interface) = view.into_inner();
    let Some((format, attachment)) = target
        .out_texture_view_format()
        // Clearing spares the chip from fetching the old picture.
        .zip(target.out_texture_color_attachment(Some(LinearRgba::BLACK)))
    else {
        return;
    };
    let Some((pipeline, bindings)) =
        quick.bind(format, target.main_texture_view(), ctx.render_device())
    else {
        return;
    };
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("finish and interface"),
        color_attachments: &[Some(attachment)],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, &bindings, &[]);
    pass.draw(0..3, 0..1);
    let Some(entity) = interface.map(|view| view.0) else {
        return;
    };
    let phase = interfaces
        .get(entity)
        .ok()
        .and_then(|view| phases.get(&view.retained_view_entity));
    if let Some(Err(error)) = phase.map(|phase| phase.render(&mut pass, world, entity)) {
        error!("Could not draw the interface: {error:?}");
    }
}

fn set_interface_aside(
    view: ViewQuery<&UiCameraView, With<Straight>>,
    interfaces: Query<&ExtractedView>,
    mut phases: ResMut<ViewSortedRenderPhases<TransparentUi>>,
    mut aside: ResMut<Aside>,
) {
    if let Ok(view) = interfaces.get(view.into_inner().0) {
        aside.interface = phases.remove(&view.retained_view_entity);
    }
}

fn return_interface(
    view: ViewQuery<&UiCameraView>,
    interfaces: Query<&ExtractedView>,
    mut phases: ResMut<ViewSortedRenderPhases<TransparentUi>>,
    mut aside: ResMut<Aside>,
) {
    if let Ok(view) = interfaces.get(view.into_inner().0) {
        let id = view.retained_view_entity;
        phases.extend(aside.interface.take().map(|phase| (id, phase)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The engine only finds a system that asks for the same data twice when it
    /// first runs, which in a client is after its window opens.
    #[test]
    fn every_pass_can_run_beside_the_world_it_draws() {
        let mut world = World::new();
        IntoSystem::into_system(choose).initialize(&mut world);
        IntoSystem::into_system(scene).initialize(&mut world);
        IntoSystem::into_system(set_scene_aside).initialize(&mut world);
        IntoSystem::into_system(return_scene).initialize(&mut world);
        IntoSystem::into_system(finish).initialize(&mut world);
        IntoSystem::into_system(set_interface_aside).initialize(&mut world);
        IntoSystem::into_system(return_interface).initialize(&mut world);
        IntoSystem::into_system(super::super::post::finish).initialize(&mut world);
    }
}
