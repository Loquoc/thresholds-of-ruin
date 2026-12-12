//! Wall-clock boundaries for --frame-stats. Read render timestamps only when
//! Bevy has returned the render world for extraction. No cross-thread locks.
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
}

#[derive(Resource, Default)]
struct RenderClock {
    marks: [Option<Instant>; 8],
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
        let (Some(start), Some(end)) = (self.start.take(), self.end.take()) else {
            return;
        };
        // There is no completed render on the first extraction.
        let [Some(a), Some(b), Some(c), Some(d), Some(e), Some(f), Some(g), Some(h)] = prior.marks
        else {
            return;
        };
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
            mark::<1>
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
pub(super) struct Window([Vec<f32>; NAMES.len()]);

impl Window {
    pub(super) fn record(&mut self, clock: &mut MainClock) {
        if let Some(sample) = clock.completed.take() {
            for (series, value) in self.0.iter_mut().zip(sample) {
                series.push(value);
            }
        }
    }

    pub(super) fn report(&self) -> serde_json::Value {
        let mut result = serde_json::Map::new();
        for (name, series) in NAMES.into_iter().zip(&self.0) {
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
        let render = RenderClock {
            marks: [0, 4, 9, 15, 22, 30, 39, 49].map(|n| Some(at(n))),
        };
        clock.start = Some(at(48));
        clock.end = Some(at(49));
        clock.finish(render, at(51), at(54));
        window.record(&mut clock);
        window.record(&mut clock);
        clock.start = Some(at(54));
        clock.end = Some(at(57));
        clock.finish(RenderClock::default(), at(59), at(60));
        window.record(&mut clock);
        let result = window.report();
        for (i, name) in NAMES.into_iter().enumerate() {
            assert_eq!(result[name]["frames"], 1);
            assert_eq!(result[name]["p95_ms"], (i + 1) as f32);
        }
        assert_eq!(Window::default().report(), serde_json::json!({}));
    }
}
