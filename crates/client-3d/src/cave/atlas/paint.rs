//! Runs the rock recipes for new faces, before the frame that shows them.
use super::{Dab, Job, FORMATS};
use crate::{cave::CaveParams, Palette};
use bevy::{
    ecs::system::SystemParam,
    mesh::VertexBufferLayout,
    prelude::*,
    render::{
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{sampler, texture_2d, texture_3d, uniform_buffer},
            BindGroupEntries, BindGroupLayoutDescriptor, BufferInitDescriptor, BufferUsages,
            CachedRenderPipelineId, ColorTargetState, ColorWrites, CommandEncoderDescriptor,
            FragmentState, LoadOp, Operations, PipelineCache, RenderPassColorAttachment,
            RenderPassDescriptor, RenderPipelineDescriptor, SamplerBindingType, ShaderStages,
            StoreOp, TextureSampleType, UniformBuffer, VertexFormat, VertexState, VertexStepMode,
        },
        renderer::{RenderDevice, RenderQueue},
        texture::GpuImage,
        ExtractSchedule, MainWorld, Render, RenderApp, RenderStartup, RenderSystems,
    },
    shader::ShaderDefVal,
};

pub(crate) fn install(app: &mut App) {
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .init_resource::<Waiting>()
            .add_systems(RenderStartup, prepare)
            .add_systems(ExtractSchedule, collect)
            // Resources are ready, and nothing has drawn the scene yet.
            .add_systems(Render, paint.in_set(RenderSystems::PrepareBindGroups));
    }
}

/// Jobs carried over until every texture and the pipeline exist.
#[derive(Resource, Default)]
struct Waiting {
    jobs: Vec<Job>,
    images: [Handle<Image>; 2],
    noise: Option<[Handle<Image>; 3]>,
}

fn collect(mut main: ResMut<MainWorld>, mut waiting: ResMut<Waiting>) {
    let Some(mut palette) = main.get_resource_mut::<Palette>() else {
        return;
    };
    let Some(atlas) = palette.bypass_change_detection().atlas.as_mut() else {
        return;
    };
    if !atlas.jobs.is_empty() {
        waiting.jobs.append(&mut atlas.jobs);
        waiting.images = atlas.images.clone();
    }
    if waiting.noise.is_none() {
        waiting.noise = atlas.noise.clone();
    }
}

#[derive(Resource)]
struct Painter {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedRenderPipelineId,
}

fn descriptor() -> (BindGroupLayoutDescriptor, RenderPipelineDescriptor) {
    let smooth = TextureSampleType::Float { filterable: true };
    let stage = ShaderStages::FRAGMENT;
    // The numbers the cave material uses, so the recipes need no second set.
    let layout = BindGroupLayoutDescriptor::new(
        "rock_paint_layout",
        &[
            uniform_buffer::<CaveParams>(false).build(100, stage),
            texture_3d(smooth).build(101, stage),
            sampler(SamplerBindingType::Filtering).build(102, stage),
            texture_3d(smooth).build(103, stage),
            texture_2d(smooth).build(104, stage),
        ],
    );
    let mut shader_defs: Vec<ShaderDefVal> = ["CAVE_PAINT", "CAVE_BAKED_NOISE", "CAVE_DIFFUSE"]
        .map(Into::into)
        .to_vec();
    shader_defs.push(ShaderDefVal::UInt("MATERIAL_BIND_GROUP".into(), 0));
    let descriptor = RenderPipelineDescriptor {
        label: Some("rock_paint".into()),
        layout: vec![layout.clone()],
        vertex: VertexState {
            shader: crate::cave::SHADER,
            shader_defs: shader_defs.clone(),
            entry_point: Some("paint_vertex".into()),
            buffers: vec![VertexBufferLayout::from_vertex_formats(
                VertexStepMode::Vertex,
                [
                    VertexFormat::Float32x2,
                    VertexFormat::Float32x3,
                    VertexFormat::Float32x3,
                    VertexFormat::Float32x2,
                    VertexFormat::Float32x2,
                ],
            )],
            ..default()
        },
        fragment: Some(FragmentState {
            shader: crate::cave::SHADER,
            shader_defs,
            entry_point: Some("paint_fragment".into()),
            targets: FORMATS
                .map(|format| {
                    Some(ColorTargetState {
                        format,
                        blend: None,
                        write_mask: ColorWrites::ALL,
                    })
                })
                .to_vec(),
            ..default()
        }),
        ..default()
    };
    (layout, descriptor)
}

fn prepare(mut commands: Commands, cache: Res<PipelineCache>, main: Option<Res<Wanted>>) {
    if main.is_none() {
        return;
    }
    let (layout, descriptor) = descriptor();
    commands.insert_resource(Painter {
        layout,
        pipeline: cache.queue_render_pipeline(descriptor),
    });
}

/// Present in the render world when the profile paints rock ahead of time.
#[derive(Resource)]
pub(crate) struct Wanted;

#[derive(SystemParam)]
struct Gpu<'w> {
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
    cache: Res<'w, PipelineCache>,
    images: Res<'w, RenderAssets<GpuImage>>,
}

fn paint(gpu: Gpu, painter: Option<Res<Painter>>, mut waiting: ResMut<Waiting>) {
    let Some(painter) = painter else {
        return;
    };
    if waiting.jobs.is_empty() {
        return;
    }
    let Some(noise) = &waiting.noise else {
        return;
    };
    let [Some(lattice), Some(sums), Some(gaps)] = noise.each_ref().map(|h| gpu.images.get(h))
    else {
        return;
    };
    let [Some(color), Some(relief)] = waiting.images.each_ref().map(|h| gpu.images.get(h)) else {
        return;
    };
    let Some(pipeline) = gpu.cache.get_render_pipeline(painter.pipeline) else {
        return;
    };
    let layout = gpu.cache.get_bind_group_layout(&painter.layout);
    let started = std::time::Instant::now();
    let draws: Vec<_> = waiting
        .jobs
        .iter()
        .map(|job| {
            let mut params = UniformBuffer::from(job.params.clone());
            params.write_buffer(&gpu.device, &gpu.queue);
            let group = gpu.device.create_bind_group(
                "rock_paint",
                &layout,
                &BindGroupEntries::with_indices((
                    (100, params.binding().expect("written above")),
                    (101, &lattice.texture_view),
                    (102, &lattice.sampler),
                    (103, &sums.texture_view),
                    (104, &gaps.texture_view),
                )),
            );
            let vertices = gpu.device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("rock_paint"),
                contents: bytemuck::cast_slice::<Dab, u8>(&job.dabs),
                usage: BufferUsages::VERTEX,
            });
            (group, vertices, job.dabs.len() as u32)
        })
        .collect();
    let mut encoder = gpu
        .device
        .create_command_encoder(&CommandEncoderDescriptor {
            label: Some("rock_paint"),
        });
    {
        let attachments = [color, relief].map(|image| {
            Some(RenderPassColorAttachment {
                view: &image.texture_view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                },
            })
        });
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("rock_paint"),
            color_attachments: &attachments,
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        for (group, vertices, count) in &draws {
            pass.set_bind_group(0, &**group, &[]);
            pass.set_vertex_buffer(0, *vertices.slice(..));
            pass.draw(0..*count, 0..1);
        }
    }
    gpu.queue.submit([encoder.finish()]);
    if crate::props::profile_builds() {
        eprintln!(
            "3d_rock_paint jobs={} triangles={} ms={:.3}",
            draws.len(),
            draws.iter().map(|(_, _, count)| count / 3).sum::<u32>(),
            started.elapsed().as_secs_f32() * 1000.0
        );
    }
    waiting.jobs.clear();
}
