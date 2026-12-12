//! Pair the pose submitted at extraction with the end of that render schedule.
//! These intervals include CPU and GPU waits. They cannot tell us which
//! frames the operating system compositor actually displayed.
use super::{Anim, Lineup, Move};
use bevy::{
    prelude::*,
    render::{Extract, ExtractSchedule, Render, RenderApp, RenderSet},
};
use std::time::Instant;

#[derive(Resource, Default)]
struct Sample {
    previous: Option<Instant>,
    step_ms: f64,
    held: bool,
    family: Option<usize>,
    phases: Vec<Option<f32>>,
}

pub(super) fn install(app: &mut App) {
    app.sub_app_mut(RenderApp)
        .init_resource::<Sample>()
        .add_systems(ExtractSchedule, sample)
        .add_systems(Render, report.in_set(RenderSet::Cleanup));
}

fn sample(
    time: Extract<Res<Time<Virtual>>>,
    lineup: Extract<Res<Lineup>>,
    actors: Extract<Query<&Anim>>,
    mut sample: ResMut<Sample>,
) {
    sample.family = lineup.shown;
    sample.held = time.is_paused();
    sample.step_ms = time.delta().as_secs_f64() * 1000.0;
    sample.phases.clear();
    for actor in &lineup.group {
        sample
            .phases
            .push(match actors.get(*actor).ok().and_then(|a| a.action) {
                Some((Move::Jump, phase)) => Some(phase),
                _ => None,
            });
    }
}

fn report(mut sample: ResMut<Sample>) {
    let now = Instant::now();
    let gap = sample
        .previous
        .replace(now)
        .map(|t| (now - t).as_secs_f64() * 1000.0);
    println!(
        "{}",
        serde_json::json!({
            "type":"3d_lineup_frame", "family":sample.family, "gap_ms":gap,
            "step_ms":sample.step_ms, "held":sample.held, "phases":sample.phases,
        })
    );
}
