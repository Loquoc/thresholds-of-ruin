//! Wall-clock boundaries for --frame-stats. Read render timestamps only when
//! Bevy has returned the render world for extraction. No cross-thread locks.
use bevy::render::{
    mesh::{allocator::allocate_and_free_meshes, RenderMesh},
    render_asset::{prepare_assets, ExtractedAssets},
    texture::GpuImage,
};
use bevy::{
    prelude::*,
    render::{Render, RenderApp, RenderSet},
};
use std::time::Instant;

const NAMES: [&str; 10] = [
    "main",
    "handoff",
    "extract",
    "commands",
    "assets",
    "meshes",
    "views",
    "queue_sort",
    "prepare",
    "render",
];

#[derive(Resource, Default)]
pub(crate) struct MainClock {
    start: Option<Instant>,
    end: Option<Instant>,
    completed: Option<[f32; NAMES.len()]>,
    assets: Option<(Payload, f32)>,
}

#[derive(Resource, Default)]
struct RenderClock {
    marks: [Option<Instant>; 8],
    payload: Payload,
    allocator_start: Option<Instant>,
    allocator_end: Option<Instant>,
}

/// Raw extracted data, before packing, padding and any deferred uploads.
#[derive(Default)]
struct Payload {
    mesh_count: u64,
    vertex_bytes: u64,
    index_bytes: u64,
    image_count: u64,
    image_bytes: u64,
}

fn extracted(
    mut clock: ResMut<RenderClock>,
    meshes: Res<ExtractedAssets<RenderMesh>>,
    images: Res<ExtractedAssets<GpuImage>>,
) {
    for (_, mesh) in &meshes.extracted {
        clock.payload.add_mesh(mesh);
    }
    for (_, image) in &images.extracted {
        clock.payload.image_count += 1;
        clock.payload.image_bytes += image.data.as_ref().map_or(0, Vec::len) as u64;
    }
    clock.marks[1] = Some(Instant::now());
}

impl Payload {
    fn add_mesh(&mut self, mesh: &Mesh) {
        self.mesh_count += 1;
        self.vertex_bytes += mesh.get_vertex_buffer_size() as u64;
        self.index_bytes += mesh.get_index_buffer_bytes().map_or(0, <[u8]>::len) as u64;
    }
}

fn allocator_start(mut clock: ResMut<RenderClock>) {
    clock.allocator_start = Some(Instant::now());
}

fn allocator_end(mut clock: ResMut<RenderClock>) {
    clock.allocator_end = Some(Instant::now());
}

fn mark<const I: usize>(mut clock: ResMut<RenderClock>) {
    clock.marks[I] = Some(Instant::now());
}

fn ms(start: Instant, end: Instant) -> f32 {
    end.duration_since(start).as_secs_f32() * 1000.0
}

impl MainClock {
    fn finish(&mut self, prior: RenderClock, enter: Instant, leave: Instant) {
        self.completed = None;
        self.assets = None;
        let (Some(start), Some(end)) = (self.start.take(), self.end.take()) else {
            return;
        };
        // There is no completed render on the first extraction.
        let [Some(a), Some(b), Some(c), Some(d), Some(e), Some(f), Some(g), Some(h)] = prior.marks
        else {
            return;
        };
        if let (Some(start), Some(end)) = (prior.allocator_start, prior.allocator_end) {
            self.assets = Some((prior.payload, ms(start, end)));
        }
        self.completed = Some([
            ms(start, end),
            ms(end, enter),
            ms(enter, leave),
            ms(a, b),
            ms(b, c),
            ms(c, d),
            ms(d, e),
            ms(e, f),
            ms(f, g),
            ms(g, h),
        ]);
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<MainClock>()
        .add_systems(First, |mut clock: ResMut<MainClock>| {
            clock.start = Some(Instant::now())
        })
        .add_systems(Last, |mut clock: ResMut<MainClock>| {
            clock.end = Some(Instant::now())
        });
    let render = app.sub_app_mut(RenderApp);
    let extract = render
        .take_extract()
        .expect("Bevy render extraction installed");
    render.set_extract(move |main, render| {
        let enter = Instant::now();
        extract(main, render);
        let leave = Instant::now();
        let prior = std::mem::take(&mut *render.resource_mut::<RenderClock>());
        main.resource_mut::<MainClock>().finish(prior, enter, leave);
    });
    // Follow existing set boundaries without forcing extra command flushes.
    use RenderSet as S;
    render.init_resource::<RenderClock>().add_systems(
        Render,
        (
            mark::<0>.before_ignore_deferred(S::ExtractCommands),
            allocator_start
                .in_set(S::PrepareAssets)
                .before_ignore_deferred(allocate_and_free_meshes),
            allocator_end
                .in_set(S::PrepareAssets)
                .after_ignore_deferred(allocate_and_free_meshes)
                .before_ignore_deferred(prepare_assets::<RenderMesh>),
            extracted
                .after_ignore_deferred(S::ExtractCommands)
                .before_ignore_deferred(S::PrepareAssets),
            mark::<2>
                .after_ignore_deferred(S::PrepareAssets)
                .before_ignore_deferred(S::PrepareMeshes),
            mark::<3>
                .after_ignore_deferred(S::PrepareMeshes)
                .before_ignore_deferred(S::ManageViews),
            mark::<4>
                .after_ignore_deferred(S::ManageViews)
                .before_ignore_deferred(S::Queue),
            mark::<5>
                .after_ignore_deferred(S::PhaseSort)
                .before_ignore_deferred(S::Prepare),
            mark::<6>
                .after_ignore_deferred(S::Prepare)
                .before_ignore_deferred(S::Render),
            mark::<7>
                .after_ignore_deferred(S::Render)
                .before_ignore_deferred(S::Cleanup),
        ),
    );
}

#[derive(Default)]
pub(super) struct Window {
    stages: [Vec<f32>; NAMES.len()],
    totals: Payload,
    allocator: Vec<f32>,
}

impl Window {
    pub(super) fn record(&mut self, clock: &mut MainClock) {
        if let Some(sample) = clock.completed.take() {
            for (series, value) in self.stages.iter_mut().zip(sample) {
                series.push(value);
            }
            if let Some((payload, elapsed)) = clock.assets.take() {
                self.allocator.push(elapsed);
                self.totals.mesh_count += payload.mesh_count;
                self.totals.vertex_bytes += payload.vertex_bytes;
                self.totals.index_bytes += payload.index_bytes;
                self.totals.image_count += payload.image_count;
                self.totals.image_bytes += payload.image_bytes;
            }
        }
    }

    pub(super) fn asset_work(&self) -> serde_json::Value {
        let allocator = super::summarize(&self.allocator).map(|s| {
            serde_json::json!({
                "mean_ms": s.mean_ms, "p50_ms": s.p50_ms, "p95_ms": s.p95_ms, "max_ms": s.max_ms,
            })
        });
        serde_json::json!({
            "frames": self.allocator.len(), "allocator_ms": allocator,
            "mesh_count": self.totals.mesh_count, "vertex_bytes": self.totals.vertex_bytes,
            "index_bytes": self.totals.index_bytes, "image_count": self.totals.image_count,
            "image_bytes": self.totals.image_bytes,
        })
    }

    pub(super) fn report(&self) -> serde_json::Value {
        let mut result = serde_json::Map::new();
        for (name, series) in NAMES.into_iter().zip(&self.stages) {
            if let Some(s) = super::summarize(series) {
                result.insert(
                    name.to_owned(),
                    serde_json::json!({
                        "frames": s.frames, "mean_ms": s.mean_ms, "p50_ms": s.p50_ms,
                        "p95_ms": s.p95_ms, "max_ms": s.max_ms,
                    }),
                );
            }
        }
        result.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completed_intervals_are_consumed_once_and_incomplete_frames_are_excluded() {
        let base = Instant::now();
        let at = |n| base + std::time::Duration::from_millis(n);
        let mut clock = MainClock::default();
        let mut window = Window::default();
        let mut render = RenderClock {
            allocator_start: Some(at(5)),
            allocator_end: Some(at(8)),
            marks: [0, 4, 9, 15, 22, 30, 39, 49].map(|n| Some(at(n))),
            ..default()
        };
        use bevy::render::mesh::{Indices, PrimitiveTopology};
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0; 3]; 3]);
        render.payload.add_mesh(&mesh);
        mesh.insert_indices(Indices::U16(vec![0, 1, 2]));
        render.payload.add_mesh(&mesh);
        mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
        render.payload.add_mesh(&mesh);
        clock.start = Some(at(48));
        clock.end = Some(at(49));
        clock.finish(render, at(51), at(54));
        window.record(&mut clock);
        window.record(&mut clock);
        clock.start = Some(at(54));
        clock.end = Some(at(57));
        clock.finish(RenderClock::default(), at(59), at(60));
        window.record(&mut clock);
        let work = window.asset_work();
        assert_eq!(work["frames"], 1);
        assert_eq!(work["mesh_count"], 3);
        assert_eq!(work["vertex_bytes"], 108);
        assert_eq!(work["index_bytes"], 18);
        assert_eq!(work["allocator_ms"]["mean_ms"], 3.0);
        assert!(Window::default().asset_work()["allocator_ms"].is_null());
        let result = window.report();
        for (i, name) in NAMES.into_iter().enumerate() {
            assert_eq!(result[name]["frames"], 1);
            assert_eq!(result[name]["p95_ms"], (i + 1) as f32);
        }
        assert_eq!(Window::default().report(), serde_json::json!({}));
    }
}
