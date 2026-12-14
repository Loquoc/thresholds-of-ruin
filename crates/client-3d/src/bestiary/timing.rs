//! Pair the pose submitted at extraction with the end of that render schedule.
//! These intervals include CPU and GPU waits. They cannot tell us which
//! frames the operating system compositor actually displayed.
use super::{Anim, Lineup, Move};
use crate::{
    creatures::{MotionProfile, Rig, J},
    frame_stats::pipeline,
};
use bevy::{
    prelude::*,
    render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems},
};
use std::time::Instant;

#[derive(Resource, Default)]
struct Sample {
    previous: Option<Instant>,
    real_step_ms: f64,
    step_ms: f64,
    held: bool,
    lead_yaw: Option<f32>,
    motion_ms: [f64; 4],
    model_materials: usize,
    family: Option<usize>,
    phases: Vec<Option<f32>>,
}

pub(super) fn install(app: &mut App) {
    pipeline::install(app);
    app.init_resource::<MotionProfile>();
    app.sub_app_mut(RenderApp)
        .init_resource::<Sample>()
        .add_systems(ExtractSchedule, sample)
        .add_systems(Render, report.in_set(RenderSystems::Cleanup));
}

type Clocks<'w> = (Res<'w, Time<Virtual>>, Res<'w, Time<Real>>);

fn sample(
    clocks: Extract<Clocks>,
    lineup: Extract<Res<Lineup>>,
    actors: Extract<Query<(&Anim, &Rig)>>,
    joints: Extract<Query<&Transform>>,
    motion: Extract<Res<MotionProfile>>,
    models: Extract<Query<&MeshMaterial3d<crate::surface::ModelMaterial>>>,
    mut sample: ResMut<Sample>,
) {
    let (time, real) = &*clocks;
    sample.family = lineup.shown;
    sample.motion_ms = motion.phases.map(|d| d.as_secs_f64() * 1000.0);
    sample.lead_yaw = lineup
        .group
        .first()
        .and_then(|&actor| actors.get(actor).ok()?.1.joint(J::Lift))
        .and_then(|lift| joints.get(lift).ok())
        .map(|t| t.rotation.to_euler(EulerRot::YXZ).0);
    sample.model_materials = models.iter().len();
    sample.held = time.is_paused();
    sample.real_step_ms = real.delta().as_secs_f64() * 1000.0;
    sample.step_ms = time.delta().as_secs_f64() * 1000.0;
    sample.phases.clear();
    for actor in &lineup.group {
        sample
            .phases
            .push(match actors.get(*actor).ok().and_then(|(a, _)| a.action) {
                Some((Move::Jump, phase)) => Some(phase),
                _ => None,
            });
    }
}

fn report(
    mut sample: ResMut<Sample>,
    clock: Res<pipeline::RenderClock>,
    shadows: Res<bevy::pbr::LightKeyCache>,
    point_map: Res<bevy::light::PointLightShadowMap>,
    directional_map: Res<bevy::light::DirectionalLightShadowMap>,
) {
    let now = Instant::now();
    let gap = sample
        .previous
        .replace(now)
        .map(|t| (now - t).as_secs_f64() * 1000.0);
    println!(
        "{}",
        serde_json::json!({
            "lead_yaw":sample.lead_yaw, "mesh_count":clock.mesh_count(), "mesh_bytes":clock.mesh_bytes(),
            "shadow_map_sizes": [point_map.size, directional_map.size],
            "pipeline_ms":clock.frame_ms(),
            "motion_ms": {"pose":sample.motion_ms[0], "robe":sample.motion_ms[1],
                "drapes":sample.motion_ms[2], "hair":sample.motion_ms[3]},
            "model_materials":sample.model_materials, "shadow_keys":shadows.len(),
            "type":"3d_lineup_frame", "family":sample.family, "gap_ms":gap,
            "real_step_ms":sample.real_step_ms,
            "step_ms":sample.step_ms, "held":sample.held, "phases":sample.phases,
        })
    );
}
