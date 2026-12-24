//! Cheaper passes over the finished picture for slow graphics chips, which
//! spend much of a frame moving it to and from memory.
use bevy::{
    anti_alias::fxaa::Fxaa,
    asset::{load_internal_asset, uuid_handle},
    core_pipeline::{
        tonemapping::{tonemapping, DebandDither, Tonemapping, TonemappingLuts},
        Core3d, Core3dSystems, FullscreenShader,
    },
    prelude::*,
    render::{
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{sampler, texture_2d, texture_3d},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::GpuImage,
        view::{ExtractedView, ViewTarget},
        Render, RenderApp, RenderStartup, RenderSystems,
    },
};

const SHADER: Handle<Shader> = uuid_handle!("5a0c8b9e-54c7-4a35-9d0b-6f8f6a3d1c42");

/// Smooths edges and maps light to the screen in one pass, in place of the
/// engine's two.
#[derive(Component, Clone, Copy, ExtractComponent)]
#[extract_app(RenderApp)]
pub(crate) struct QuickFinish;

pub(super) fn build(app: &mut App, profile: &super::RenderProfile) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    if profile.quick_finish {
        load_internal_asset!(app, SHADER, "../finish.wesl", Shader::from_wesl);
        app.add_plugins(ExtractComponentPlugin::<QuickFinish>::default());
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .add_systems(RenderStartup, start)
                .add_systems(Render, prepare.in_set(RenderSystems::Prepare))
                .add_systems(
                    Core3d,
                    finish.after(tonemapping).in_set(Core3dSystems::PostProcess),
                );
        }
    }
    if profile.compact_color {
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(
                Render,
                compact
                    .after(RenderSystems::ExtractCommands)
                    // Scene pipelines read the format as early as this.
                    .before(RenderSystems::PrepareAssets)
                    .before(RenderSystems::PrepareMeshes)
                    .before(RenderSystems::CreateViews),
            );
        }
    }
}

/// Only the filmic table is supported, and only on pictures in light units.
pub(super) fn quicken(camera: &mut EntityCommands) {
    camera
        .remove::<Fxaa>()
        .insert((QuickFinish, Tonemapping::None, DebandDither::Disabled));
}

#[derive(Resource)]
struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    screen: FullscreenShader,
    made: Vec<(TextureFormat, CachedRenderPipelineId)>,
}

fn start(mut commands: Commands, screen: Res<FullscreenShader>) {
    commands.insert_resource(Pipeline {
        layout: BindGroupLayoutDescriptor::new(
            "quick_finish",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    texture_2d(TextureSampleType::Float { filterable: false }),
                    texture_3d(TextureSampleType::Float { filterable: true }),
                    sampler(SamplerBindingType::Filtering),
                ),
            ),
        ),
        screen: screen.clone(),
        made: Vec::new(),
    });
}

impl Pipeline {
    fn describe(&self, format: TextureFormat) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("quick_finish".into()),
            layout: vec![self.layout.clone()],
            vertex: self.screen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: SHADER,
                targets: vec![Some(ColorTargetState {
                    format,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        }
    }

    fn get(&self, format: TextureFormat) -> Option<CachedRenderPipelineId> {
        self.made.iter().find(|made| made.0 == format).map(|m| m.1)
    }
}

fn prepare(
    mut pipeline: ResMut<Pipeline>,
    cache: Res<PipelineCache>,
    views: Query<&ExtractedView, With<QuickFinish>>,
) {
    for view in &views {
        if pipeline.get(view.target_format).is_none() {
            let id = cache.queue_render_pipeline(pipeline.describe(view.target_format));
            pipeline.made.push((view.target_format, id));
        }
    }
}

fn finish(
    view: ViewQuery<(&ViewTarget, &ExtractedView), With<QuickFinish>>,
    pipeline: Res<Pipeline>,
    cache: Res<PipelineCache>,
    luts: Res<TonemappingLuts>,
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
) {
    let (target, view) = view.into_inner();
    let Some(ready) = pipeline
        .get(view.target_format)
        .and_then(|id| cache.get_render_pipeline(id))
    else {
        return;
    };
    let Some(table) = images.get(&luts.tony_mc_mapface) else {
        return;
    };
    let post = target.post_process_write();
    let bindings = ctx.render_device().create_bind_group(
        "quick_finish",
        &cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((post.source, &table.texture_view, &table.sampler)),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("quick_finish"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: post.destination,
                depth_slice: None,
                resolve_target: None,
                // Every pixel is replaced, and clearing is what spares a tiled
                // chip from fetching the old ones.
                ops: Operations {
                    load: LoadOp::Clear(default()),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    pass.set_pipeline(ready);
    pass.set_bind_group(0, &bindings, &[]);
    pass.draw(0..3, 0..1);
}

fn compact(device: Res<RenderDevice>, mut views: Query<&mut ExtractedView>) {
    if !device
        .features()
        .contains(WgpuFeatures::RG11B10UFLOAT_RENDERABLE)
    {
        return;
    }
    for mut view in &mut views {
        view.target_format = compacted(view.target_format);
    }
}

/// Half the memory for the same range. Nothing reads the picture's alpha, and
/// light is never negative.
fn compacted(format: TextureFormat) -> TextureFormat {
    match format {
        TextureFormat::Rgba16Float => TextureFormat::Rg11b10Ufloat,
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_wide_pictures_are_compacted() {
        assert_eq!(
            compacted(TextureFormat::Rgba16Float),
            TextureFormat::Rg11b10Ufloat
        );
        assert_eq!(
            compacted(TextureFormat::Rgba8UnormSrgb),
            TextureFormat::Rgba8UnormSrgb
        );
    }
}
