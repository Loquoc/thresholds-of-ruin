//! Wall-clock boundaries for --frame-stats. Read render timestamps only when
//! Bevy has returned the render world for extraction. No cross-thread locks.
use bevy::render::{
    mesh::{allocator::allocate_and_free_meshes, RenderMesh},
    render_asset::{prepare_assets, ExtractedAssets},
    texture::GpuImage,
    view::prepare_windows,
};
use bevy::{
    prelude::*,
    render::{Render, RenderApp, RenderSystems},
};
use std::time::Instant;

const NAMES: [&str; 11] = [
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
    "window_prepare",
];

#[derive(Resource, Default)]
pub(crate) struct MainClock {
    start: Option<Instant>,
    end: Option<Instant>,
    completed: Option<[f32; NAMES.len()]>,
    assets: Option<(Payload, f32)>,
}

#[derive(Resource, Default)]
pub(crate) struct RenderClock {
    // Main-world intervals that produced the pose in this render world.
    submission: Option<[f32; 3]>,
    marks: [Option<Instant>; 10],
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
    in_place_meshes: u64,
    reused_index_bytes: u64,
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

impl RenderClock {
    fn stages(&self, [main, handoff, extract]: [f32; 3]) -> Option<[f32; NAMES.len()]> {
        let [Some(a), Some(b), Some(c), Some(d), Some(e), Some(f), Some(g), Some(h), Some(window_start), Some(window_end)] =
            self.marks
        else {
            return None;
        };
        Some([
            main,
            handoff,
            extract,
            ms(a, b),
            ms(b, c),
            ms(c, d),
            ms(d, e),
            ms(e, f),
            ms(f, g),
            ms(g, h),
            // This interval is nested within views, including scheduler
            // overhead around acquisition of the next swapchain texture.
            ms(window_start, window_end),
        ])
    }

    /// Read in Cleanup, before the next extraction takes these timestamps.
    pub(crate) fn frame_ms(&self) -> Option<serde_json::Value> {
        let stages = self.stages(self.submission?)?;
        Some(
            NAMES
                .into_iter()
                .zip(stages)
                .map(|(name, ms)| (name.to_owned(), ms.into()))
                .collect::<serde_json::Map<_, _>>()
                .into(),
        )
    }

    pub(crate) fn record_in_place(&mut self, bytes: usize) {
        self.payload.in_place_meshes += 1;
        self.payload.reused_index_bytes += bytes as u64;
    }

    pub(crate) fn mesh_count(&self) -> u64 {
        self.payload.mesh_count
    }

    pub(crate) fn mesh_bytes(&self) -> u64 {
        self.payload.vertex_bytes + self.payload.index_bytes
    }
}

impl MainClock {
    fn finish(&mut self, prior: RenderClock, enter: Instant, leave: Instant) -> Option<[f32; 3]> {
        self.completed = None;
        self.assets = None;
        let start = self.start.take()?;
        let end = self.end.take()?;
        let submission = [ms(start, end), ms(end, enter), ms(enter, leave)];
        // The window records overlapping main and render schedules. A pose
        // trace instead follows the submission into its own render schedule.
        self.completed = prior.stages(submission);
        if let (Some(_), Some(start), Some(end)) =
            (self.completed, prior.allocator_start, prior.allocator_end)
        {
            self.assets = Some((prior.payload, ms(start, end)));
        }
        Some(submission)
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
    let mut extract = render
        .take_extract()
        .expect("Bevy render extraction installed");
    render.set_extract(move |main, render| {
        let enter = Instant::now();
        extract(main, render);
        let leave = Instant::now();
        let mut clock = render.resource_mut::<RenderClock>();
        let prior = std::mem::take(&mut *clock);
        clock.submission = main.resource_mut::<MainClock>().finish(prior, enter, leave);
    });
    // Follow existing set boundaries without forcing extra command flushes.
    use RenderSystems as S;
    render.init_resource::<RenderClock>().add_systems(
        Render,
        (
            mark::<0>.before_ignore_deferred(S::ExtractCommands),
            allocator_start
                .in_set(S::PrepareAssets)
                .before_ignore_deferred(crate::surface::stream::UpdateVertices)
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
                .before_ignore_deferred(S::CreateViews),
            mark::<8>
                .in_set(S::PrepareViews)
                .before_ignore_deferred(prepare_windows),
            mark::<9>
                .in_set(S::PrepareViews)
                .after_ignore_deferred(prepare_windows),
            mark::<4>
                .after_ignore_deferred(S::PrepareViews)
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
                self.totals.in_place_meshes += payload.in_place_meshes;
                self.totals.reused_index_bytes += payload.reused_index_bytes;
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
            "in_place_meshes": self.totals.in_place_meshes,
            "reused_index_bytes": self.totals.reused_index_bytes,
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
            marks: [0, 4, 9, 15, 22, 30, 39, 49, 16, 19].map(|n| Some(at(n))),
            ..default()
        };
        use bevy::mesh::{Indices, PrimitiveTopology};
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0; 3]; 3]);
        render.payload.add_mesh(&mesh);
        mesh.insert_indices(Indices::U16(vec![0, 1, 2]));
        render.payload.add_mesh(&mesh);
        mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
        render.payload.add_mesh(&mesh);
        render.record_in_place(6);
        clock.start = Some(at(48));
        clock.end = Some(at(49));
        assert!(render.frame_ms().is_none());
        render.submission = Some([21.0, 22.0, 23.0]);
        let frame = render.frame_ms().unwrap();
        assert_eq!(frame["main"], 21.0);
        assert_eq!(frame["extract"], 23.0);
        assert_eq!(frame["render"], 10.0);
        assert_eq!(render.mesh_bytes(), 126);
        assert_eq!(clock.finish(render, at(51), at(54)), Some([1.0, 2.0, 3.0]));
        window.record(&mut clock);
        window.record(&mut clock);
        clock.start = Some(at(54));
        clock.end = Some(at(57));
        assert_eq!(
            clock.finish(RenderClock::default(), at(59), at(60)),
            Some([3.0, 2.0, 1.0])
        );
        window.record(&mut clock);
        let work = window.asset_work();
        assert_eq!(work["frames"], 1);
        assert_eq!(work["mesh_count"], 3);
        assert_eq!(work["vertex_bytes"], 108);
        assert_eq!(work["index_bytes"], 18);
        assert_eq!(work["in_place_meshes"], 1);
        assert_eq!(work["reused_index_bytes"], 6);
        assert_eq!(work["allocator_ms"]["mean_ms"], 3.0);
        assert!(Window::default().asset_work()["allocator_ms"].is_null());
        let result = window.report();
        for (i, name) in NAMES.into_iter().enumerate() {
            assert_eq!(result[name]["frames"], 1);
            let expected = if name == "window_prepare" {
                3.0
            } else {
                (i + 1) as f32
            };
            assert_eq!(result[name]["p95_ms"], expected);
        }
        assert_eq!(Window::default().report(), serde_json::json!({}));
    }
}
